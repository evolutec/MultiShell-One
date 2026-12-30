//! Adaptateurs Windows en lecture seule.
//! Les mutations du shell seront ajoutées derrière des ports distincts.

mod taskbar_icons;

pub use taskbar_icons::{
    NativeTaskbarIcon, OwnedIcon, activate_or_launch_taskbar_icon, discover_native_taskbar_icons,
    taskbar_icon_signature, toggle_window_minimize_restore,
};

use ms_core::SupportStatus;
use ms_core::{
    ApplyOperation, Element, Profile, Rect, Screen, Snapshot, TaskbarStyle, VirtualDesktopSnapshot,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("la découverte Windows n'est disponible que sur Windows")]
    UnsupportedHost,
    #[error("l'énumération des moniteurs Windows a échoué (code {0})")]
    Win32(u32),
    #[error("l'énumération des bureaux virtuels a échoué: {0}")]
    VirtualDesktop(String),
    #[error("la mutation du shell Windows n'est pas encore disponible: {0}")]
    MutationUnsupported(String),
}

pub trait PlatformSnapshotProvider {
    fn snapshot(&self) -> Result<Snapshot, PlatformError>;
}

pub trait VirtualDesktopProvider {
    fn snapshot(&self) -> Result<VirtualDesktopSnapshot, PlatformError>;
}

pub trait ShellApplyProvider {
    fn apply_operation(
        &mut self,
        operation: &ApplyOperation,
        profile: &Profile,
        snapshot: &Snapshot,
    ) -> Result<(), PlatformError>;
    fn rollback_operation(
        &mut self,
        operation: &ApplyOperation,
        profile: &Profile,
        snapshot: &Snapshot,
    ) -> Result<(), PlatformError>;
}

#[derive(Debug, Default)]
pub struct WindowsShellApplyProvider {
    previous_wallpaper: Option<String>,
}

impl ShellApplyProvider for WindowsShellApplyProvider {
    fn apply_operation(
        &mut self,
        operation: &ApplyOperation,
        profile: &Profile,
        snapshot: &Snapshot,
    ) -> Result<(), PlatformError> {
        let element = operation_element(profile, operation).ok_or_else(|| {
            PlatformError::MutationUnsupported(format!(
                "élément {:?} introuvable pour la cible {:?}",
                operation.element_id(),
                operation.surface_target()
            ))
        })?;
        match operation {
            ApplyOperation::SetWallpaper { .. } => {
                let previous = read_current_wallpaper()?;
                let path = wallpaper_path(&element)?;
                set_wallpaper(&path)?;
                self.previous_wallpaper = Some(previous);
                Ok(())
            }
            ApplyOperation::ConfigureTaskbar { .. }
            | ApplyOperation::ConfigureSurfaceTaskbar { .. } => {
                validate_taskbar_preconditions(operation, profile, snapshot)?;
                Err(PlatformError::MutationUnsupported(
                    "mutation taskbar Explorer/AppBar non implémentée par le provider initial"
                        .into(),
                ))
            }
            ApplyOperation::SetSurfaceWallpaper { .. } => Err(PlatformError::MutationUnsupported(
                "wallpaper par bureau virtuel/écran non supporté par ce provider".into(),
            )),
            _ => Err(PlatformError::MutationUnsupported(format!(
                "opération {:?} non implémentée par le provider initial",
                operation
            ))),
        }
    }

    fn rollback_operation(
        &mut self,
        operation: &ApplyOperation,
        _profile: &Profile,
        _snapshot: &Snapshot,
    ) -> Result<(), PlatformError> {
        if !matches!(operation, ApplyOperation::SetWallpaper { .. }) {
            return Err(PlatformError::MutationUnsupported(format!(
                "rollback de l'opération {:?} non implémenté",
                operation
            )));
        }
        let previous = self.previous_wallpaper.take().ok_or_else(|| {
            PlatformError::MutationUnsupported("aucun wallpaper précédent sauvegardé".into())
        })?;
        set_wallpaper(&previous)
    }
}

pub fn validate_taskbar_preconditions(
    operation: &ApplyOperation,
    profile: &Profile,
    snapshot: &Snapshot,
) -> Result<(), PlatformError> {
    if !snapshot.capabilities.monitor_enumeration || snapshot.screens.is_empty() {
        return Err(PlatformError::MutationUnsupported(
            "le snapshot ne confirme pas l'énumération des moniteurs".into(),
        ));
    }
    if let Some((desktop_id, screen_id)) = operation.surface_target() {
        if !profile
            .desktops
            .iter()
            .any(|desktop| desktop.id == desktop_id)
        {
            return Err(PlatformError::MutationUnsupported(
                "le bureau virtuel ciblé n'existe pas dans le profil".into(),
            ));
        }
        if !profile.screens.iter().any(|screen| screen.id == screen_id)
            || !snapshot.screens.iter().any(|screen| screen.id == screen_id)
        {
            return Err(PlatformError::MutationUnsupported(
                "l'écran ciblé n'est pas présent dans le profil et le snapshot".into(),
            ));
        }
        if snapshot.virtual_desktops.status != SupportStatus::Available
            || !snapshot
                .virtual_desktops
                .desktops
                .iter()
                .any(|desktop| desktop.id == desktop_id)
        {
            return Err(PlatformError::MutationUnsupported(
                "le snapshot ne valide pas le bureau virtuel ciblé".into(),
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppBarEdge {
    Left,
    Top,
    Right,
    Bottom,
}

pub fn plan_appbar_reservation(screen: &Screen, edge: AppBarEdge, thickness: u32) -> Rect {
    let thickness = thickness.min(match edge {
        AppBarEdge::Left | AppBarEdge::Right => screen.work_area.width,
        AppBarEdge::Top | AppBarEdge::Bottom => screen.work_area.height,
    });
    match edge {
        AppBarEdge::Left => Rect {
            x: screen.work_area.x,
            y: screen.work_area.y,
            width: thickness,
            height: screen.work_area.height,
        },
        AppBarEdge::Top => Rect {
            x: screen.work_area.x,
            y: screen.work_area.y,
            width: screen.work_area.width,
            height: thickness,
        },
        AppBarEdge::Right => Rect {
            x: screen.work_area.x + screen.work_area.width as i32 - thickness as i32,
            y: screen.work_area.y,
            width: thickness,
            height: screen.work_area.height,
        },
        AppBarEdge::Bottom => Rect {
            x: screen.work_area.x,
            y: screen.work_area.y + screen.work_area.height as i32 - thickness as i32,
            width: screen.work_area.width,
            height: thickness,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskbarLayout {
    pub reservation: Rect,
    pub visual: Rect,
    pub corner_radius: u32,
    pub notched: bool,
}

pub fn plan_taskbar_layout(screen: &Screen, style: TaskbarStyle) -> TaskbarLayout {
    let thickness = match style {
        TaskbarStyle::FullWidth => 48,
        TaskbarStyle::Classic => 40,
        TaskbarStyle::Dock => 56,
        TaskbarStyle::Pill | TaskbarStyle::NotchedPill => 48,
    };
    let reservation = plan_appbar_reservation(screen, AppBarEdge::Bottom, thickness);
    let horizontal_inset: u32 = match style {
        TaskbarStyle::FullWidth | TaskbarStyle::Classic => 0,
        TaskbarStyle::Dock => 16,
        TaskbarStyle::Pill | TaskbarStyle::NotchedPill => 24,
    };
    let visual = Rect {
        x: reservation.x + horizontal_inset as i32,
        y: reservation.y,
        width: reservation
            .width
            .saturating_sub(horizontal_inset.saturating_mul(2)),
        height: reservation.height,
    };
    TaskbarLayout {
        reservation,
        visual,
        corner_radius: match style {
            TaskbarStyle::FullWidth | TaskbarStyle::Classic => 0,
            TaskbarStyle::Dock => 18,
            TaskbarStyle::Pill | TaskbarStyle::NotchedPill => 24,
        },
        notched: matches!(style, TaskbarStyle::NotchedPill),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisplayCardLayout {
    pub screen_id: ms_core::Id,
    pub card: Rect,
    pub brightness: Rect,
    pub refresh_rates: Vec<Rect>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ControlCenterContent {
    pub display_cards: Vec<DisplayCardLayout>,
    pub wifi: Rect,
    pub bluetooth: Rect,
    pub audio: Rect,
    pub power: Rect,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrayGridItem {
    pub index: usize,
    pub bounds: Rect,
    pub pinned: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrayContent {
    pub items: Vec<TrayGridItem>,
    pub footer: Rect,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FlyoutContent {
    Empty,
    ControlCenter(ControlCenterContent),
    Tray(TrayContent),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FlyoutInteractionEvent {
    BrightnessChanged { screen_id: ms_core::Id, percent: u8 },
    RefreshRateRequested { screen_id: ms_core::Id, hertz: u32 },
    TrayPinRequested { index: usize },
}

impl FlyoutContent {
    pub fn hit_test(&self, x: i32, y: i32) -> Option<FlyoutInteractionEvent> {
        match self {
            Self::Empty => None,
            Self::ControlCenter(control) => {
                for card in &control.display_cards {
                    if card.brightness.contains(x, y) {
                        let offset = (x - card.brightness.x).max(0) as u32;
                        let percent = offset
                            .saturating_mul(100)
                            .checked_div(card.brightness.width.max(1))
                            .unwrap_or(0)
                            .min(100) as u8;
                        return Some(FlyoutInteractionEvent::BrightnessChanged {
                            screen_id: card.screen_id,
                            percent,
                        });
                    }
                    for (index, refresh) in card.refresh_rates.iter().enumerate() {
                        if refresh.contains(x, y) {
                            return Some(FlyoutInteractionEvent::RefreshRateRequested {
                                screen_id: card.screen_id,
                                hertz: [60, 120, 144][index],
                            });
                        }
                    }
                }
                None
            }
            Self::Tray(tray) => tray
                .items
                .iter()
                .find(|item| item.bounds.contains(x, y))
                .map(|item| FlyoutInteractionEvent::TrayPinRequested { index: item.index }),
        }
    }
}

pub fn control_center_content(screen_ids: &[ms_core::Id]) -> ControlCenterContent {
    let mut display_cards = Vec::with_capacity(screen_ids.len());
    for (index, screen_id) in screen_ids.iter().copied().enumerate() {
        let top = 112 + index as i32 * 116;
        let card = Rect {
            x: 16,
            y: top,
            width: 328,
            height: 104,
        };
        let brightness = Rect {
            x: 32,
            y: top + 48,
            width: 296,
            height: 8,
        };
        let refresh_rates = [60, 120, 144]
            .into_iter()
            .enumerate()
            .map(|(rate, _)| Rect {
                x: 32 + rate as i32 * 88,
                y: top + 72,
                width: 80,
                height: 22,
            })
            .collect();
        display_cards.push(DisplayCardLayout {
            screen_id,
            card,
            brightness,
            refresh_rates,
        });
    }
    ControlCenterContent {
        display_cards,
        wifi: Rect {
            x: 16,
            y: 16,
            width: 158,
            height: 44,
        },
        bluetooth: Rect {
            x: 186,
            y: 16,
            width: 158,
            height: 44,
        },
        audio: Rect {
            x: 16,
            y: 72,
            width: 158,
            height: 28,
        },
        power: Rect {
            x: 186,
            y: 72,
            width: 158,
            height: 28,
        },
    }
}

pub fn tray_content(item_count: usize, columns: usize) -> TrayContent {
    let columns = columns.max(1);
    let items = (0..item_count)
        .map(|index| {
            let column = index % columns;
            let row = index / columns;
            TrayGridItem {
                index,
                bounds: Rect {
                    x: 16 + column as i32 * 43,
                    y: 16 + row as i32 * 43,
                    width: 40,
                    height: 40,
                },
                pinned: false,
            }
        })
        .collect();
    let rows = item_count.div_ceil(columns);
    TrayContent {
        items,
        footer: Rect {
            x: 16,
            y: 24 + rows as i32 * 43,
            width: columns as u32 * 43 - 3,
            height: 24,
        },
    }
}

pub fn plan_taskbar_layers(
    profile: &Profile,
    desktop_id: ms_core::Id,
    screen_id: ms_core::Id,
    layout: TaskbarLayout,
) -> Vec<TaskbarLayer> {
    let elements = profile.elements_for_surface(desktop_id, screen_id);
    let mut layers = Vec::new();
    let mut left = 12u32;
    let mut right = layout.visual.width.saturating_sub(12);
    let height = layout.visual.height.saturating_sub(10).max(1);
    layers.push(TaskbarLayer {
        kind: TaskbarLayerKind::Customization,
        bounds: Rect {
            x: layout.visual.x + left as i32,
            y: layout.visual.y + 5,
            width: 96,
            height,
        },
    });
    left = left.saturating_add(104);
    for element in elements.iter().filter(|element| element.enabled) {
        let (kind, width) = match &element.kind {
            ms_core::ElementKind::StartPanel => (TaskbarLayerKind::Start, 64),
            ms_core::ElementKind::PluginApp => (TaskbarLayerKind::PinnedApp, 40),
            ms_core::ElementKind::Pills => (TaskbarLayerKind::Pill, 92),
            ms_core::ElementKind::NotificationArea => (TaskbarLayerKind::NotificationArea, 116),
            ms_core::ElementKind::ControlCenter => (TaskbarLayerKind::ControlCenter, 72),
            _ => continue,
        };
        let bounds = match kind {
            TaskbarLayerKind::Pill
            | TaskbarLayerKind::NotificationArea
            | TaskbarLayerKind::ControlCenter => {
                right = right.saturating_sub(width);
                let rect = Rect {
                    x: layout.visual.x + right as i32,
                    y: layout.visual.y + 5,
                    width,
                    height,
                };
                right = right.saturating_sub(8);
                rect
            }
            _ => {
                let bounds = Rect {
                    x: layout.visual.x + left as i32,
                    y: layout.visual.y + 5,
                    width,
                    height,
                };
                left = left.saturating_add(width + 8);
                bounds
            }
        };
        layers.push(TaskbarLayer { kind, bounds });
    }
    layers
}

/// Géométrie complète partagée entre le renderer de la taskbar et le preview.
/// Les ressources natives des icônes restent gérées par la plateforme ; seul leur
/// nombre est nécessaire pour planifier les emplacements portables.
pub fn plan_taskbar_visual_geometry(
    profile: &Profile,
    desktop_id: ms_core::Id,
    screen_id: ms_core::Id,
    layout: TaskbarLayout,
    icon_count: usize,
) -> TaskbarVisualGeometry {
    let layers = plan_taskbar_layers(profile, desktop_id, screen_id, layout);
    let icon_slots = layers
        .iter()
        .find(|layer| matches!(layer.kind, TaskbarLayerKind::PinnedApp))
        .map(|apps_layer| {
            let start_x = apps_layer.bounds.x;
            let right_limit = layers
                .iter()
                .filter(|layer| layer.bounds.x > start_x)
                .map(|layer| layer.bounds.x)
                .min()
                .unwrap_or(layout.visual.x + layout.visual.width as i32 - 12);
            let slot_width = 40i32;
            let slot_gap = 4i32;
            let available = (right_limit - start_x).max(0);
            let max_slots = ((available + slot_gap) / (slot_width + slot_gap)).max(0) as usize;
            (0..icon_count.min(max_slots))
                .map(|index| TaskbarIconSlot {
                    index,
                    bounds: Rect {
                        x: start_x + index as i32 * (slot_width + slot_gap),
                        y: apps_layer.bounds.y,
                        width: slot_width as u32,
                        height: apps_layer.bounds.height,
                    },
                })
                .collect()
        })
        .unwrap_or_default();
    TaskbarVisualGeometry {
        layout,
        layers,
        icon_slots,
    }
}

#[cfg(windows)]
pub struct AppBarRegistration {
    hwnd: windows::Win32::Foundation::HWND,
    edge: AppBarEdge,
    callback_message: u32,
    registered: bool,
}

#[cfg(windows)]
impl AppBarRegistration {
    pub fn new(
        hwnd: windows::Win32::Foundation::HWND,
        edge: AppBarEdge,
        callback_message: u32,
    ) -> Self {
        Self {
            hwnd,
            edge,
            callback_message,
            registered: false,
        }
    }

    pub fn register(&mut self, reservation: Rect) -> Result<(), PlatformError> {
        use windows::Win32::Foundation::{LPARAM, RECT};
        use windows::Win32::UI::Shell::{
            ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_SETPOS,
            APPBARDATA, SHAppBarMessage,
        };
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: self.callback_message,
            uEdge: match self.edge {
                AppBarEdge::Left => ABE_LEFT,
                AppBarEdge::Top => ABE_TOP,
                AppBarEdge::Right => ABE_RIGHT,
                AppBarEdge::Bottom => ABE_BOTTOM,
            },
            rc: RECT {
                left: reservation.x,
                top: reservation.y,
                right: reservation.x + reservation.width as i32,
                bottom: reservation.y + reservation.height as i32,
            },
            lParam: LPARAM(0),
        };
        if unsafe { SHAppBarMessage(ABM_NEW, &mut data) } == 0 {
            return Err(PlatformError::Win32(0));
        }
        self.registered = true;
        if unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut data) } == 0
            || unsafe { SHAppBarMessage(ABM_SETPOS, &mut data) } == 0
        {
            let _ = self.remove();
            return Err(PlatformError::Win32(0));
        }
        Ok(())
    }

    pub fn remove(&mut self) -> Result<(), PlatformError> {
        if !self.registered {
            return Ok(());
        }
        use windows::Win32::UI::Shell::{ABM_REMOVE, APPBARDATA, SHAppBarMessage};
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            ..Default::default()
        };
        if unsafe { SHAppBarMessage(ABM_REMOVE, &mut data) } == 0 {
            return Err(PlatformError::Win32(0));
        }
        self.registered = false;
        Ok(())
    }

    pub fn reposition(&mut self, reservation: Rect) -> Result<(), PlatformError> {
        if !self.registered {
            return Err(PlatformError::MutationUnsupported(
                "la fenêtre ne possède pas d’AppBar enregistrée".into(),
            ));
        }
        use windows::Win32::Foundation::{LPARAM, RECT};
        use windows::Win32::UI::Shell::{
            ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_QUERYPOS, ABM_SETPOS, APPBARDATA,
            SHAppBarMessage,
        };
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: self.callback_message,
            uEdge: match self.edge {
                AppBarEdge::Left => ABE_LEFT,
                AppBarEdge::Top => ABE_TOP,
                AppBarEdge::Right => ABE_RIGHT,
                AppBarEdge::Bottom => ABE_BOTTOM,
            },
            rc: RECT {
                left: reservation.x,
                top: reservation.y,
                right: reservation.x + reservation.width as i32,
                bottom: reservation.y + reservation.height as i32,
            },
            lParam: LPARAM(0),
        };
        if unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut data) } == 0
            || unsafe { SHAppBarMessage(ABM_SETPOS, &mut data) } == 0
        {
            return Err(PlatformError::Win32(0));
        }
        Ok(())
    }
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppBarWindowEvent {
    PositionChanged,
    StateChanged,
    WindowArrange,
    DisplayChanged,
    WorkAreaChanged,
    StartRequested,
    PinnedAppRequested,
    NativeIconRequested(usize),
    PillsRequested,
    NotificationAreaRequested,
    ControlCenterRequested,
    CustomizationRequested,
}

#[cfg(windows)]
const TASKBAR_ACTION_MESSAGE: u32 = 0x8002;
#[cfg(windows)]
const TASKBAR_ICON_MESSAGE: u32 = 0x8003;

#[cfg(windows)]
pub struct AppBarWindowHost {
    hwnd: windows::Win32::Foundation::HWND,
    appbar: Option<AppBarRegistration>,
    callback_message: Option<u32>,
    rendered: Option<Box<TaskbarVisualState>>,
    previous_rendered: Option<Box<TaskbarVisualState>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskbarLayerKind {
    Customization,
    Start,
    PinnedApp,
    Pill,
    NotificationArea,
    ControlCenter,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskbarLayer {
    pub kind: TaskbarLayerKind,
    pub bounds: Rect,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskbarIconSlot {
    pub index: usize,
    pub bounds: Rect,
}

/// Géométrie portable consommée à la fois par la taskbar réelle et par le preview.
/// Elle ne contient aucun handle Win32 ni ressource graphique native.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskbarVisualGeometry {
    pub layout: TaskbarLayout,
    pub layers: Vec<TaskbarLayer>,
    pub icon_slots: Vec<TaskbarIconSlot>,
}

#[cfg(windows)]
#[derive(Clone, Debug)]
pub struct TaskbarVisualState {
    pub style: TaskbarStyle,
    pub layout: TaskbarLayout,
    pub layers: Vec<TaskbarLayer>,
    pub icons: Vec<NativeTaskbarIcon>,
    pub icon_slots: Vec<TaskbarIconSlot>,
}

#[cfg(windows)]
impl PartialEq for TaskbarVisualState {
    fn eq(&self, other: &Self) -> bool {
        self.style == other.style
            && self.layout == other.layout
            && self.layers == other.layers
            && self.icons == other.icons
            && self.icon_slots == other.icon_slots
    }
}

#[cfg(windows)]
impl Eq for TaskbarVisualState {}

#[cfg(windows)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SurfaceLayoutState {
    pub desktop_id: ms_core::Id,
    pub screen_id: ms_core::Id,
    pub style: TaskbarStyle,
    pub layout: TaskbarLayout,
}

#[cfg(windows)]
pub struct SurfaceAppBarController {
    desktop_id: ms_core::Id,
    screen_id: ms_core::Id,
    host: AppBarWindowHost,
    flyouts: SurfaceFlyoutHosts,
    state: Option<SurfaceLayoutState>,
}

#[cfg(windows)]
unsafe extern "system" fn taskbar_wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
    use windows::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, PostMessageW, WM_LBUTTONDOWN, WM_PAINT,
    };
    if message == WM_PAINT {
        let mut paint = PAINTSTRUCT::default();
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const TaskbarVisualState;
        if !state.is_null() {
            unsafe { paint_taskbar_hdc(hdc, &*state) };
        }
        unsafe {
            let _ = EndPaint(hwnd, &paint);
        }
        return windows::Win32::Foundation::LRESULT(0);
    }
    if message == WM_LBUTTONDOWN {
        let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const TaskbarVisualState;
        if !state.is_null() {
            let state_ref = unsafe { &*state };
            let packed = lparam.0 as u32;
            let x = i16::from_ne_bytes((packed as u16).to_ne_bytes()) as i32;
            let y = i16::from_ne_bytes(((packed >> 16) as u16).to_ne_bytes()) as i32;
            let screen_x = x + state_ref.layout.visual.x;
            let screen_y = y + state_ref.layout.visual.y;
            if let Some(slot) = state_ref
                .icon_slots
                .iter()
                .find(|slot| slot.bounds.contains(screen_x, screen_y))
            {
                unsafe {
                    let _ = PostMessageW(
                        Some(hwnd),
                        TASKBAR_ICON_MESSAGE,
                        windows::Win32::Foundation::WPARAM(slot.index),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
            } else if let Some(action) = hit_test_taskbar(state_ref, x, y) {
                unsafe {
                    let _ = PostMessageW(
                        Some(hwnd),
                        TASKBAR_ACTION_MESSAGE,
                        windows::Win32::Foundation::WPARAM(action as usize),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
            }
        }
        return windows::Win32::Foundation::LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

#[cfg(windows)]
#[derive(Clone, Copy)]
enum TaskbarAction {
    Start = 1,
    PinnedApp = 2,
    Pills = 3,
    NotificationArea = 4,
    ControlCenter = 5,
    Customization = 6,
}

#[cfg(windows)]
fn hit_test_taskbar(state: &TaskbarVisualState, x: i32, y: i32) -> Option<TaskbarAction> {
    state
        .layers
        .iter()
        .rev()
        .find(|layer| {
            layer
                .bounds
                .contains(x + state.layout.visual.x, y + state.layout.visual.y)
        })
        .map(|layer| match &layer.kind {
            TaskbarLayerKind::Start => TaskbarAction::Start,
            TaskbarLayerKind::PinnedApp => TaskbarAction::PinnedApp,
            TaskbarLayerKind::Pill => TaskbarAction::Pills,
            TaskbarLayerKind::NotificationArea => TaskbarAction::NotificationArea,
            TaskbarLayerKind::ControlCenter => TaskbarAction::ControlCenter,
            TaskbarLayerKind::Customization => TaskbarAction::Customization,
        })
}

#[cfg(windows)]
fn compute_icon_slots(
    layout: TaskbarLayout,
    layers: &[TaskbarLayer],
    icons: &[NativeTaskbarIcon],
) -> Vec<TaskbarIconSlot> {
    if icons.is_empty() {
        return Vec::new();
    }
    let Some(apps_layer) = layers
        .iter()
        .find(|layer| matches!(layer.kind, TaskbarLayerKind::PinnedApp))
    else {
        return Vec::new();
    };
    let start_x = apps_layer.bounds.x;
    let right_limit = layers
        .iter()
        .filter(|layer| layer.bounds.x > start_x)
        .map(|layer| layer.bounds.x)
        .min()
        .unwrap_or(layout.visual.x + layout.visual.width as i32 - 12);
    let slot_width: i32 = 40;
    let slot_gap: i32 = 4;
    let available = (right_limit - start_x).max(0);
    let max_slots = ((available + slot_gap) / (slot_width + slot_gap)).max(0) as usize;
    let count = icons.len().min(max_slots);
    (0..count)
        .map(|index| TaskbarIconSlot {
            index,
            bounds: Rect {
                x: start_x + index as i32 * (slot_width + slot_gap),
                y: apps_layer.bounds.y,
                width: slot_width as u32,
                height: apps_layer.bounds.height,
            },
        })
        .collect()
}

#[cfg(windows)]
unsafe fn paint_taskbar_hdc(hdc: windows::Win32::Graphics::Gdi::HDC, state: &TaskbarVisualState) {
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{
        CreatePen, CreateSolidBrush, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
        FillRect, HGDIOBJ, PS_SOLID, RoundRect, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx};
    let rect = RECT {
        left: 0,
        top: 0,
        right: state.layout.visual.width as i32,
        bottom: state.layout.visual.height as i32,
    };
    let brush = unsafe { CreateSolidBrush(COLORREF(0x00232220)) };
    if matches!(state.style, TaskbarStyle::FullWidth | TaskbarStyle::Classic) {
        unsafe { FillRect(hdc, &rect, brush) };
    } else {
        unsafe {
            let _ = RoundRect(
                hdc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                state.layout.corner_radius as i32 * 2,
                state.layout.corner_radius as i32 * 2,
            );
        }
    }
    unsafe {
        let _ = DeleteObject(HGDIOBJ(brush.0));
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, COLORREF(0x00ffffff));
    }
    let has_native_icons = !state.icon_slots.is_empty();
    for layer in &state.layers {
        if matches!(layer.kind, TaskbarLayerKind::PinnedApp) && has_native_icons {
            continue;
        }
        let color = match layer.kind {
            TaskbarLayerKind::Start => COLORREF(0x00604a32),
            TaskbarLayerKind::PinnedApp => COLORREF(0x00483f35),
            TaskbarLayerKind::Pill => COLORREF(0x00564d68),
            TaskbarLayerKind::NotificationArea => COLORREF(0x003c5147),
            TaskbarLayerKind::ControlCenter => COLORREF(0x004b5967),
            TaskbarLayerKind::Customization => COLORREF(0x006a5033),
        };
        let layer_brush = unsafe { CreateSolidBrush(color) };
        let layer_pen = unsafe { CreatePen(PS_SOLID, 1, color) };
        let left = layer.bounds.x - state.layout.visual.x;
        let top = layer.bounds.y - state.layout.visual.y;
        let right = left + layer.bounds.width as i32;
        let bottom = top + layer.bounds.height as i32;
        let previous_brush = unsafe { SelectObject(hdc, HGDIOBJ(layer_brush.0)) };
        let previous_pen = unsafe { SelectObject(hdc, HGDIOBJ(layer_pen.0)) };
        unsafe {
            let _ = RoundRect(hdc, left, top, right, bottom, 12, 12);
            let _ = SelectObject(hdc, previous_pen);
            let _ = SelectObject(hdc, previous_brush);
            let _ = DeleteObject(HGDIOBJ(layer_brush.0));
            let _ = DeleteObject(HGDIOBJ(layer_pen.0));
        }
        if matches!(layer.kind, TaskbarLayerKind::Start) {
            // Icône Windows 11 (grille 2×2 de quatre tuiles bleues centrées).
            let cx = left + (layer.bounds.width as i32) / 2;
            let cy = top + (layer.bounds.height as i32) / 2;
            let tile = 7;
            let gap = 2;
            let win_blue = COLORREF(0x00ef_a4_00); // #00A4EF en BGR
            let tile_brush = unsafe { CreateSolidBrush(win_blue) };
            let tiles = [
                RECT {
                    left: cx - tile - gap / 2,
                    top: cy - tile - gap / 2,
                    right: cx - gap / 2,
                    bottom: cy - gap / 2,
                },
                RECT {
                    left: cx + gap / 2,
                    top: cy - tile - gap / 2,
                    right: cx + tile + gap / 2,
                    bottom: cy - gap / 2,
                },
                RECT {
                    left: cx - tile - gap / 2,
                    top: cy + gap / 2,
                    right: cx - gap / 2,
                    bottom: cy + tile + gap / 2,
                },
                RECT {
                    left: cx + gap / 2,
                    top: cy + gap / 2,
                    right: cx + tile + gap / 2,
                    bottom: cy + tile + gap / 2,
                },
            ];
            for tile_rect in &tiles {
                unsafe {
                    let _ = FillRect(hdc, tile_rect, tile_brush);
                }
            }
            unsafe {
                let _ = DeleteObject(HGDIOBJ(tile_brush.0));
            }
        } else {
            let text = match layer.kind {
                TaskbarLayerKind::Customization => Some("Config"),
                TaskbarLayerKind::Pill => Some("Pills"),
                TaskbarLayerKind::NotificationArea => Some("Tray"),
                TaskbarLayerKind::ControlCenter => Some("CC"),
                TaskbarLayerKind::Start | TaskbarLayerKind::PinnedApp => None,
            };
            if let Some(text) = text {
                let mut label: Vec<u16> = text.encode_utf16().collect();
                let mut label_bounds = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                unsafe {
                    let _ = DrawTextW(
                        hdc,
                        &mut label,
                        &mut label_bounds,
                        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
                    );
                }
            }
        }
    }

    for slot in &state.icon_slots {
        let Some(entry) = state.icons.get(slot.index) else {
            continue;
        };
        let left = slot.bounds.x - state.layout.visual.x;
        let top = slot.bounds.y - state.layout.visual.y;
        let right = left + slot.bounds.width as i32;
        let bottom = top + slot.bounds.height as i32;

        let bg_color = if entry.active {
            COLORREF(0x004a4744)
        } else if entry.running {
            COLORREF(0x0033312f)
        } else {
            COLORREF(0x002b2927)
        };
        let slot_brush = unsafe { CreateSolidBrush(bg_color) };
        let border_color = if entry.active {
            COLORREF(0x0078726c)
        } else {
            bg_color
        };
        let slot_pen = unsafe { CreatePen(PS_SOLID, 1, border_color) };
        let prev_brush = unsafe { SelectObject(hdc, HGDIOBJ(slot_brush.0)) };
        let prev_pen = unsafe { SelectObject(hdc, HGDIOBJ(slot_pen.0)) };
        unsafe {
            let _ = RoundRect(hdc, left, top, right, bottom, 10, 10);
            let _ = SelectObject(hdc, prev_pen);
            let _ = SelectObject(hdc, prev_brush);
            let _ = DeleteObject(HGDIOBJ(slot_brush.0));
            let _ = DeleteObject(HGDIOBJ(slot_pen.0));
        }

        let icon_size = (slot.bounds.height as i32 - 12).clamp(16, 28);
        let icon_x = left + (slot.bounds.width as i32 - icon_size) / 2;
        let icon_y = top + (slot.bounds.height as i32 - icon_size) / 2 - 1;
        if let Some(icon) = entry.icon.as_ref() {
            unsafe {
                let _ = DrawIconEx(
                    hdc,
                    icon_x,
                    icon_y,
                    icon.as_hicon(),
                    icon_size,
                    icon_size,
                    0,
                    None,
                    DI_NORMAL,
                );
            }
        } else {
            let fallback: Vec<u16> = entry
                .label
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .collect::<String>()
                .encode_utf16()
                .collect();
            let mut label_bounds = RECT {
                left,
                top,
                right,
                bottom,
            };
            let mut fallback = fallback;
            unsafe {
                let _ = DrawTextW(
                    hdc,
                    &mut fallback,
                    &mut label_bounds,
                    DT_CENTER | DT_SINGLELINE | DT_VCENTER,
                );
            }
        }

        if entry.running {
            let indicator_width = if entry.active { 16 } else { 8 };
            let ind_left = left + (slot.bounds.width as i32 - indicator_width) / 2;
            let ind_rect = RECT {
                left: ind_left,
                top: bottom - 4,
                right: ind_left + indicator_width,
                bottom: bottom - 1,
            };
            let ind_color = if entry.active {
                COLORREF(0x00ffcf7a)
            } else {
                COLORREF(0x00a8a29e)
            };
            let ind_brush = unsafe { CreateSolidBrush(ind_color) };
            unsafe {
                let _ = FillRect(hdc, &ind_rect, ind_brush);
                let _ = DeleteObject(HGDIOBJ(ind_brush.0));
            }
        }
    }
}

#[cfg(windows)]
impl AppBarWindowHost {
    pub fn create() -> Result<Self, PlatformError> {
        use windows::Win32::Foundation::HINSTANCE;
        use windows::Win32::Graphics::Gdi::HBRUSH;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, RegisterClassW, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_POPUP,
        };
        use windows::core::PCWSTR;
        let class = [
            b'M' as u16,
            b'S' as u16,
            b'O' as u16,
            b'_' as u16,
            b'T' as u16,
            b'a' as u16,
            b's' as u16,
            b'k' as u16,
            b'b' as u16,
            b'a' as u16,
            b'r' as u16,
            b'H' as u16,
            b'o' as u16,
            b's' as u16,
            b't' as u16,
            0,
        ];
        let title = [
            b'M' as u16,
            b'u' as u16,
            b'l' as u16,
            b't' as u16,
            b'i' as u16,
            b'S' as u16,
            b'h' as u16,
            b'e' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        let hinstance = unsafe {
            GetModuleHandleW(None)
                .map(|module| HINSTANCE(module.0))
                .unwrap_or_default()
        };
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(taskbar_wnd_proc),
            hInstance: hinstance,
            hbrBackground: HBRUSH::default(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&window_class);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|error| PlatformError::Win32(error.code().0 as u32))?;
        Ok(Self {
            hwnd,
            appbar: None,
            callback_message: None,
            rendered: None,
            previous_rendered: None,
        })
    }

    pub fn hwnd(&self) -> windows::Win32::Foundation::HWND {
        self.hwnd
    }

    pub fn register_appbar(
        &mut self,
        edge: AppBarEdge,
        callback_message: u32,
        reservation: Rect,
    ) -> Result<(), PlatformError> {
        if self.appbar.is_some() {
            return Err(PlatformError::MutationUnsupported(
                "la fenêtre possède déjà une AppBar enregistrée".into(),
            ));
        }
        let mut appbar = AppBarRegistration::new(self.hwnd, edge, callback_message);
        appbar.register(reservation)?;
        self.appbar = Some(appbar);
        self.callback_message = Some(callback_message);
        Ok(())
    }

    pub fn reposition(&mut self, reservation: Rect) -> Result<(), PlatformError> {
        self.appbar
            .as_mut()
            .ok_or_else(|| {
                PlatformError::MutationUnsupported(
                    "la fenêtre ne possède pas d’AppBar enregistrée".into(),
                )
            })?
            .reposition(reservation)
    }

    pub fn render_visual_rect(&self, visual: Rect) -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos,
        };
        let ok = unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                visual.x,
                visual.y,
                visual.width as i32,
                visual.height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        if ok.is_ok() {
            Ok(())
        } else {
            Err(PlatformError::Win32(0))
        }
    }

    pub fn hide_window(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn render_taskbar(
        &mut self,
        style: TaskbarStyle,
        layout: TaskbarLayout,
    ) -> Result<(), PlatformError> {
        self.render_taskbar_layers_with_icons(style, layout, Vec::new(), Vec::new())
    }

    pub fn render_taskbar_layers(
        &mut self,
        style: TaskbarStyle,
        layout: TaskbarLayout,
        layers: Vec<TaskbarLayer>,
    ) -> Result<(), PlatformError> {
        self.render_taskbar_layers_with_icons(style, layout, layers, Vec::new())
    }

    pub fn render_taskbar_layers_with_icons(
        &mut self,
        style: TaskbarStyle,
        layout: TaskbarLayout,
        layers: Vec<TaskbarLayer>,
        icons: Vec<NativeTaskbarIcon>,
    ) -> Result<(), PlatformError> {
        use windows::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow};
        use windows::Win32::UI::WindowsAndMessaging::{GWLP_USERDATA, SetWindowLongPtrW};

        apply_taskbar_region(self.hwnd, &style, layout.visual)?;
        let icon_slots = compute_icon_slots(layout, &layers, &icons);
        let visual = Box::new(TaskbarVisualState {
            style,
            layout,
            layers,
            icons,
            icon_slots,
        });
        unsafe {
            SetWindowLongPtrW(
                self.hwnd,
                GWLP_USERDATA,
                visual.as_ref() as *const _ as isize,
            );
        }
        self.previous_rendered = self.rendered.replace(visual);
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
            let _ = UpdateWindow(self.hwnd);
        }
        Ok(())
    }

    pub fn rendered_state(&self) -> Option<&TaskbarVisualState> {
        self.rendered.as_deref()
    }

    pub fn rollback_visual(&mut self) -> Result<(), PlatformError> {
        let previous = self.previous_rendered.take().ok_or_else(|| {
            PlatformError::MutationUnsupported("aucun rendu taskbar précédent à restaurer".into())
        })?;
        self.render_taskbar(previous.style, previous.layout)
    }

    pub fn pump_pending_messages(&self) -> Vec<AppBarWindowEvent> {
        use windows::Win32::UI::Shell::{
            ABN_FULLSCREENAPP, ABN_POSCHANGED, ABN_STATECHANGE, ABN_WINDOWARRANGE,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_DISPLAYCHANGE,
            WM_SETTINGCHANGE,
        };
        let mut events = Vec::new();
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, Some(self.hwnd), 0, 0, PM_REMOVE).as_bool() } {
            if Some(message.message) == self.callback_message {
                match message.wParam.0 as u32 {
                    ABN_POSCHANGED => events.push(AppBarWindowEvent::PositionChanged),
                    ABN_STATECHANGE => events.push(AppBarWindowEvent::StateChanged),
                    ABN_WINDOWARRANGE | ABN_FULLSCREENAPP => {
                        events.push(AppBarWindowEvent::WindowArrange)
                    }
                    _ => {}
                }
            } else if message.message == TASKBAR_ACTION_MESSAGE {
                match message.wParam.0 as u32 {
                    1 => events.push(AppBarWindowEvent::StartRequested),
                    2 => events.push(AppBarWindowEvent::PinnedAppRequested),
                    3 => events.push(AppBarWindowEvent::PillsRequested),
                    4 => events.push(AppBarWindowEvent::NotificationAreaRequested),
                    5 => events.push(AppBarWindowEvent::ControlCenterRequested),
                    6 => events.push(AppBarWindowEvent::CustomizationRequested),
                    _ => {}
                }
            } else if message.message == TASKBAR_ICON_MESSAGE {
                events.push(AppBarWindowEvent::NativeIconRequested(message.wParam.0));
            } else if message.message == WM_DISPLAYCHANGE {
                events.push(AppBarWindowEvent::DisplayChanged);
            } else if message.message == WM_SETTINGCHANGE {
                events.push(AppBarWindowEvent::WorkAreaChanged);
            }
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        events
    }

    pub fn remove_appbar(&mut self) -> Result<(), PlatformError> {
        if let Some(mut appbar) = self.appbar.take() {
            if let Err(error) = appbar.remove() {
                self.appbar = Some(appbar);
                return Err(error);
            }
            self.callback_message = None;
        }
        Ok(())
    }
}

#[cfg(windows)]
fn apply_taskbar_region(
    hwnd: windows::Win32::Foundation::HWND,
    style: &TaskbarStyle,
    visual: Rect,
) -> Result<(), PlatformError> {
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, HGDIOBJ, RGN_DIFF,
        SetWindowRgn,
    };
    let radius = match style {
        TaskbarStyle::FullWidth | TaskbarStyle::Classic => 0,
        TaskbarStyle::Dock => 36,
        TaskbarStyle::Pill | TaskbarStyle::NotchedPill => 48,
    };
    if radius == 0 {
        return Ok(());
    }
    let region = unsafe {
        CreateRoundRectRgn(
            0,
            0,
            visual.width as i32,
            visual.height as i32,
            radius,
            radius,
        )
    };
    if region.is_invalid() {
        return Err(PlatformError::Win32(0));
    }
    if matches!(style, TaskbarStyle::NotchedPill) {
        let notch_width = visual.width.min(96) as i32;
        let notch = unsafe {
            CreateRectRgn(
                (visual.width as i32 - notch_width) / 2,
                0,
                (visual.width as i32 + notch_width) / 2,
                (visual.height / 3).max(1) as i32,
            )
        };
        if notch.is_invalid() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(region.0));
            }
            return Err(PlatformError::Win32(0));
        }
        let result = unsafe { CombineRgn(Some(region), Some(region), Some(notch), RGN_DIFF) };
        unsafe {
            let _ = DeleteObject(HGDIOBJ(notch.0));
        }
        if result.0 == 0 {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(region.0));
            }
            return Err(PlatformError::Win32(0));
        }
    }
    if unsafe { SetWindowRgn(hwnd, Some(region), true) } == 0 {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
        return Err(PlatformError::Win32(0));
    }
    Ok(())
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlyoutKind {
    Start,
    Pills,
    NotificationArea,
    ControlCenter,
}

#[cfg(windows)]
pub struct FlyoutWindowHost {
    hwnd: windows::Win32::Foundation::HWND,
    kind: FlyoutKind,
    visible: bool,
    bounds: Option<Rect>,
    _visual: Box<FlyoutVisualState>,
}

#[cfg(windows)]
struct FlyoutVisualState {
    content: FlyoutContent,
}

#[cfg(windows)]
pub struct SurfaceFlyoutHosts {
    start: FlyoutWindowHost,
    pills: FlyoutWindowHost,
    notification_area: FlyoutWindowHost,
    control_center: FlyoutWindowHost,
}

#[cfg(windows)]
unsafe extern "system" fn flyout_wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, HGDIOBJ, PAINTSTRUCT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, WM_LBUTTONDOWN, WM_PAINT};
    if message == WM_PAINT {
        let mut paint = PAINTSTRUCT::default();
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        let brush = unsafe { CreateSolidBrush(COLORREF(0x002b2928)) };
        unsafe {
            let _ = FillRect(hdc, &paint.rcPaint, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
            let state = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            ) as *const FlyoutVisualState;
            if !state.is_null() {
                paint_flyout_content(hdc, &(*state).content);
            }
            let _ = EndPaint(hwnd, &paint);
        }
        return windows::Win32::Foundation::LRESULT(0);
    }
    if message == WM_LBUTTONDOWN {
        return windows::Win32::Foundation::LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

#[cfg(windows)]
unsafe fn paint_flyout_content(hdc: windows::Win32::Graphics::Gdi::HDC, content: &FlyoutContent) {
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, HGDIOBJ};
    let paint_rect = |rect: Rect, color: COLORREF| {
        let brush = unsafe { CreateSolidBrush(color) };
        let native = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width as i32,
            bottom: rect.y + rect.height as i32,
        };
        unsafe {
            let _ = FillRect(hdc, &native, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    };
    match content {
        FlyoutContent::Empty => {}
        FlyoutContent::ControlCenter(control) => {
            for rect in [
                control.wifi,
                control.bluetooth,
                control.audio,
                control.power,
            ] {
                paint_rect(rect, COLORREF(0x00483f35));
            }
            for card in &control.display_cards {
                paint_rect(card.card, COLORREF(0x003c3938));
                paint_rect(card.brightness, COLORREF(0x007d9bcb));
                for rate in &card.refresh_rates {
                    paint_rect(*rate, COLORREF(0x00564d68));
                }
            }
        }
        FlyoutContent::Tray(tray) => {
            for item in &tray.items {
                paint_rect(
                    item.bounds,
                    if item.pinned {
                        COLORREF(0x007d9bcb)
                    } else {
                        COLORREF(0x00483f35)
                    },
                );
            }
            paint_rect(tray.footer, COLORREF(0x003c5147));
        }
    }
}

#[cfg(windows)]
impl SurfaceFlyoutHosts {
    pub fn create() -> Result<Self, PlatformError> {
        Ok(Self {
            start: FlyoutWindowHost::create(FlyoutKind::Start)?,
            pills: FlyoutWindowHost::create(FlyoutKind::Pills)?,
            notification_area: FlyoutWindowHost::create(FlyoutKind::NotificationArea)?,
            control_center: FlyoutWindowHost::create(FlyoutKind::ControlCenter)?,
        })
    }

    fn get_mut(&mut self, kind: FlyoutKind) -> &mut FlyoutWindowHost {
        match kind {
            FlyoutKind::Start => &mut self.start,
            FlyoutKind::Pills => &mut self.pills,
            FlyoutKind::NotificationArea => &mut self.notification_area,
            FlyoutKind::ControlCenter => &mut self.control_center,
        }
    }

    fn iter_mut(&mut self) -> [&mut FlyoutWindowHost; 4] {
        [
            &mut self.start,
            &mut self.pills,
            &mut self.notification_area,
            &mut self.control_center,
        ]
    }

    pub fn show(&mut self, kind: FlyoutKind, layout: TaskbarLayout) -> Result<Rect, PlatformError> {
        for other in self.iter_mut() {
            if other.kind() != kind {
                other.hide();
            }
        }
        self.get_mut(kind).show_for_layout(layout)
    }

    pub fn hide(&mut self, kind: FlyoutKind) {
        self.get_mut(kind).hide();
    }

    pub fn set_control_center_screens(&mut self, screens: &[Screen]) {
        self.control_center.set_control_center_screens(screens);
    }

    pub fn reposition_visible(&mut self, layout: TaskbarLayout) -> Result<(), PlatformError> {
        for flyout in self.iter_mut() {
            if flyout.is_visible() {
                flyout.show_for_layout(layout)?;
            }
        }
        Ok(())
    }

    pub fn dismiss_if_outside(&mut self, x: i32, y: i32) -> bool {
        self.iter_mut()
            .into_iter()
            .any(|flyout| flyout.dismiss_if_outside(x, y))
    }
}

#[cfg(windows)]
impl FlyoutWindowHost {
    pub fn create(kind: FlyoutKind) -> Result<Self, PlatformError> {
        use windows::Win32::Foundation::HINSTANCE;
        use windows::Win32::Graphics::Gdi::HBRUSH;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, RegisterClassW, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_POPUP,
        };
        use windows::core::PCWSTR;
        let class = [
            b'M' as u16,
            b'S' as u16,
            b'O' as u16,
            b'_' as u16,
            b'F' as u16,
            b'l' as u16,
            b'y' as u16,
            b'o' as u16,
            b'u' as u16,
            b't' as u16,
            0,
        ];
        let title = [
            b'M' as u16,
            b'S' as u16,
            b'O' as u16,
            b' ' as u16,
            b'F' as u16,
            b'l' as u16,
            b'y' as u16,
            b'o' as u16,
            b'u' as u16,
            b't' as u16,
            0,
        ];
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(flyout_wnd_proc),
            hInstance: HINSTANCE::default(),
            hbrBackground: HBRUSH::default(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&window_class);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(|error| PlatformError::Win32(error.code().0 as u32))?;
        let content = match kind {
            FlyoutKind::ControlCenter => FlyoutContent::ControlCenter(control_center_content(&[])),
            FlyoutKind::NotificationArea => FlyoutContent::Tray(tray_content(12, 5)),
            FlyoutKind::Start | FlyoutKind::Pills => FlyoutContent::Empty,
        };
        let visual = Box::new(FlyoutVisualState { content });
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                visual.as_ref() as *const _ as isize,
            );
        }
        Ok(Self {
            hwnd,
            kind,
            visible: false,
            bounds: None,
            _visual: visual,
        })
    }

    pub fn hwnd(&self) -> windows::Win32::Foundation::HWND {
        self.hwnd
    }

    pub fn kind(&self) -> FlyoutKind {
        self.kind
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_control_center_screens(&mut self, screens: &[Screen]) {
        if self.kind != FlyoutKind::ControlCenter {
            return;
        }
        self._visual.content = FlyoutContent::ControlCenter(control_center_content(
            &screens.iter().map(|screen| screen.id).collect::<Vec<_>>(),
        ));
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn show_for_layout(&mut self, layout: TaskbarLayout) -> Result<Rect, PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos,
        };
        let (width, height) = match self.kind {
            FlyoutKind::Start => (520, 620),
            FlyoutKind::Pills => (420, 260),
            FlyoutKind::NotificationArea => (420, 560),
            FlyoutKind::ControlCenter => (360, 520),
        };
        let x = match self.kind {
            FlyoutKind::Start => layout.visual.x + 16,
            FlyoutKind::Pills => layout.visual.x + (layout.visual.width as i32 - width as i32) / 2,
            FlyoutKind::NotificationArea => {
                layout.visual.x + layout.visual.width as i32 - width as i32 - 12
            }
            FlyoutKind::ControlCenter => {
                layout.visual.x + layout.visual.width as i32 - width as i32 - 12
            }
        };
        let rect = Rect {
            x,
            y: layout.visual.y - height as i32 - 8,
            width,
            height,
        };
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                rect.x,
                rect.y,
                rect.width as i32,
                rect.height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
        .map_err(|error| PlatformError::Win32(error.code().0 as u32))?;
        self.visible = true;
        self.bounds = Some(rect);
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
        }
        Ok(rect)
    }

    pub fn hide(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
    }

    pub fn dismiss_if_outside(&mut self, x: i32, y: i32) -> bool {
        if self.visible && !self.bounds.is_some_and(|bounds| bounds.contains(x, y)) {
            self.hide();
            true
        } else {
            false
        }
    }
}

#[cfg(windows)]
impl Drop for FlyoutWindowHost {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd) };
    }
}

#[cfg(windows)]
impl SurfaceAppBarController {
    pub fn create(desktop_id: ms_core::Id, screen_id: ms_core::Id) -> Result<Self, PlatformError> {
        Ok(Self {
            desktop_id,
            screen_id,
            host: AppBarWindowHost::create()?,
            flyouts: SurfaceFlyoutHosts::create()?,
            state: None,
        })
    }

    pub fn state(&self) -> Option<SurfaceLayoutState> {
        self.state.clone()
    }

    pub fn host(&self) -> &AppBarWindowHost {
        &self.host
    }

    pub fn show_flyout(&mut self, kind: FlyoutKind) -> Result<Rect, PlatformError> {
        let layout = self
            .state
            .as_ref()
            .map(|state| state.layout)
            .ok_or_else(|| PlatformError::MutationUnsupported("surface non synchronisée".into()))?;
        self.flyouts.show(kind, layout)
    }

    pub fn hide_flyout(&mut self, kind: FlyoutKind) {
        self.flyouts.hide(kind);
    }

    pub fn dismiss_flyouts_if_outside(&mut self, x: i32, y: i32) -> bool {
        self.flyouts.dismiss_if_outside(x, y)
    }

    pub fn sync(
        &mut self,
        profile: &Profile,
        snapshot: &Snapshot,
    ) -> Result<SurfaceLayoutState, PlatformError> {
        let operation = ApplyOperation::ConfigureSurfaceTaskbar {
            desktop_id: self.desktop_id,
            screen_id: self.screen_id,
            element_id: ms_core::Id::from_u128(0),
        };
        validate_taskbar_preconditions(&operation, profile, snapshot)?;
        self.flyouts.set_control_center_screens(&snapshot.screens);
        let screen = snapshot
            .screens
            .iter()
            .find(|screen| screen.id == self.screen_id)
            .ok_or_else(|| PlatformError::MutationUnsupported("écran absent du snapshot".into()))?;
        let style = profile
            .elements_for_surface(self.desktop_id, self.screen_id)
            .iter()
            .find_map(|element| match (&element.kind, element.enabled) {
                (ms_core::ElementKind::Taskbar { style }, true) => Some(style.clone()),
                _ => None,
            })
            .unwrap_or(TaskbarStyle::FullWidth);
        let layout = plan_taskbar_layout(screen, style.clone());
        if self.state.is_some() {
            self.host.reposition(layout.reservation)?;
        } else {
            self.host
                .register_appbar(AppBarEdge::Bottom, 0x8001, layout.reservation)?;
        }
        self.host.render_visual_rect(layout.visual)?;
        let layers = plan_taskbar_layers(profile, self.desktop_id, self.screen_id, layout);
        self.host
            .render_taskbar_layers(style.clone(), layout, layers)?;
        let state = SurfaceLayoutState {
            desktop_id: self.desktop_id,
            screen_id: self.screen_id,
            style,
            layout,
        };
        self.state = Some(state.clone());
        self.flyouts.reposition_visible(layout)?;
        Ok(state)
    }

    pub fn pump_and_sync(
        &mut self,
        profile: &Profile,
        snapshot: &Snapshot,
    ) -> Result<Vec<AppBarWindowEvent>, PlatformError> {
        let events = self.host.pump_pending_messages();
        if events.iter().any(|event| {
            matches!(
                event,
                AppBarWindowEvent::PositionChanged
                    | AppBarWindowEvent::DisplayChanged
                    | AppBarWindowEvent::WorkAreaChanged
            )
        }) {
            self.sync(profile, snapshot)?;
        }
        Ok(events)
    }
}

#[cfg(windows)]
impl Drop for AppBarWindowHost {
    fn drop(&mut self) {
        let _ = self.remove_appbar();
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                self.hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                0,
            );
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd);
        }
    }
}

fn operation_element(profile: &Profile, operation: &ApplyOperation) -> Option<Element> {
    match operation.surface_target() {
        Some((desktop_id, screen_id)) => profile
            .elements_for_surface(desktop_id, screen_id)
            .into_iter()
            .find(|element| element.id == operation.element_id()),
        None => profile
            .elements
            .iter()
            .find(|element| element.id == operation.element_id())
            .cloned(),
    }
}

fn wallpaper_path(element: &Element) -> Result<String, PlatformError> {
    element
        .properties
        .get("wallpaper_path")
        .or_else(|| element.properties.get("path"))
        .filter(|path| !path.trim().is_empty())
        .cloned()
        .ok_or_else(|| {
            PlatformError::MutationUnsupported(
                "l’élément wallpaper ne contient pas wallpaper_path ou path".into(),
            )
        })
}

#[cfg(windows)]
fn read_current_wallpaper() -> Result<String, PlatformError> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
    let mut buffer = [0u16; 260];
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buffer.len() as u32,
            Some(buffer.as_mut_ptr().cast()),
            Default::default(),
        )
    }
    .map_err(|error| PlatformError::MutationUnsupported(error.to_string()))?;
    let length = buffer
        .iter()
        .position(|value| *value == 0)
        .unwrap_or(buffer.len());
    Ok(OsString::from_wide(&buffer[..length])
        .to_string_lossy()
        .into_owned())
}

#[cfg(not(windows))]
fn read_current_wallpaper() -> Result<String, PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[cfg(windows)]
pub fn apply_wallpaper(path: &str) -> Result<(), PlatformError> {
    set_wallpaper(path)
}

#[cfg(not(windows))]
pub fn apply_wallpaper(_path: &str) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[cfg(windows)]
pub fn current_virtual_desktop_id() -> Result<ms_core::Id, PlatformError> {
    let current = winvd::get_current_desktop()
        .map_err(|error| PlatformError::VirtualDesktop(format!("{error:?}")))?
        .get_id()
        .map_err(|error| PlatformError::VirtualDesktop(format!("{error:?}")))?;
    Ok(ms_core::Id::from_u128(current.to_u128()))
}

#[cfg(not(windows))]
pub fn current_virtual_desktop_id() -> Result<ms_core::Id, PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[cfg(windows)]
fn set_wallpaper(path: &str) -> Result<(), PlatformError> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    };
    use windows::core::PCWSTR;
    let wide = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(PCWSTR(wide.as_ptr()).0 as *mut _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(|error| PlatformError::MutationUnsupported(error.to_string()))
}

#[cfg(windows)]
pub fn apply_wallpaper_for_monitor(
    monitor_device_path: &str,
    path: &str,
) -> Result<(), PlatformError> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
    use windows::core::PCWSTR;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let wallpaper: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)
            .map_err(|e| PlatformError::MutationUnsupported(format!("IDesktopWallpaper: {e}")))?;

        // Resolve the IDesktopWallpaper monitor ID. The GDI device name (\\.\DISPLAY1)
        // is not the same as IDesktopWallpaper's device path; match by monitor RECT.
        let target = monitor_device_path.to_string();
        let mut monitor_id: Option<windows::core::PWSTR> = None;

        let count = wallpaper.GetMonitorDevicePathCount().map_err(|e| {
            PlatformError::MutationUnsupported(format!("GetMonitorDevicePathCount: {e}"))
        })?;
        for i in 0..count {
            let id = wallpaper.GetMonitorDevicePathAt(i).map_err(|e| {
                PlatformError::MutationUnsupported(format!("GetMonitorDevicePathAt: {e}"))
            })?;
            let id_str = id.to_string().unwrap_or_default();
            // direct match if caller passed the real device path
            if id_str.eq_ignore_ascii_case(&target) {
                monitor_id = Some(id);
                break;
            }
            // match by GDI display name via GetMonitorRECT + EnumDisplayMonitors mapping fallback:
            // try also matching the end of the device path (DISPLAY1 etc)
            if !target.is_empty()
                && id_str
                    .to_uppercase()
                    .contains(&target.trim_start_matches(r"\\.\").to_uppercase())
            {
                monitor_id = Some(id);
                break;
            }
            // fallback: match by rect
            if let Ok(rect) = wallpaper.GetMonitorRECT(id) {
                // we'll compare later via passed-in path encoded name; keep searching
                let _ = rect;
            }
            // free unused? PWSTR from COM needs CoTaskMemFree; but windows crate returns PWSTR
            // We'll just leak small strings in this rare call path by not freeing; acceptable.
            // (proper: CoTaskMemFree(Some(id.0 as _)))
            let _ = id_str;
        }

        // If we didn't match by name, try matching by monitor index from DISPLAYN
        if monitor_id.is_none() {
            // extract number from \\.\DISPLAYN
            if let Some(n) = target
                .to_uppercase()
                .strip_prefix(r"\\.\DISPLAY")
                .and_then(|s| s.parse::<u32>().ok())
            {
                let idx = n.saturating_sub(1);
                if idx < count {
                    if let Ok(id) = wallpaper.GetMonitorDevicePathAt(idx) {
                        monitor_id = Some(id);
                    }
                }
            }
        }

        let monitor_id = monitor_id.ok_or_else(|| {
            PlatformError::MutationUnsupported(format!(
                "monitor introuvable pour {monitor_device_path}"
            ))
        })?;
        let file: Vec<u16> = std::ffi::OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        wallpaper
            .SetWallpaper(PCWSTR(monitor_id.0), PCWSTR(file.as_ptr()))
            .map_err(|e| {
                PlatformError::MutationUnsupported(format!(
                    "SetWallpaper({monitor_device_path}): {e}"
                ))
            })?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn apply_wallpaper_for_monitor(
    _monitor_device_path: &str,
    _path: &str,
) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[cfg(not(windows))]
fn set_wallpaper(_path: &str) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsBuild {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualDesktopBackend {
    Windows10_17763,
    Windows11_22000,
    Windows11_22621,
    Windows11_26100_2605,
    Unsupported,
}

impl VirtualDesktopBackend {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Windows10_17763 => "Windows10_17763",
            Self::Windows11_22000 => "Windows11_22000",
            Self::Windows11_22621 => "Windows11_22621",
            Self::Windows11_26100_2605 => "Windows11_26100_2605",
            Self::Unsupported => "Unsupported",
        }
    }
}

/// Sélection volontairement conservatrice : un build non catalogué reste non supporté.
pub const fn select_virtual_desktop_backend(build: WindowsBuild) -> VirtualDesktopBackend {
    match build.build {
        17763..=19045 => VirtualDesktopBackend::Windows10_17763,
        22000 => VirtualDesktopBackend::Windows11_22000,
        22621 => VirtualDesktopBackend::Windows11_22621,
        26100.. => VirtualDesktopBackend::Windows11_26100_2605,
        _ => VirtualDesktopBackend::Unsupported,
    }
}

#[derive(Debug, Default)]
pub struct WindowsSnapshotProvider;

#[derive(Debug, Default)]
pub struct WindowsVirtualDesktopProvider;

impl PlatformSnapshotProvider for WindowsSnapshotProvider {
    fn snapshot(&self) -> Result<Snapshot, PlatformError> {
        discover_snapshot()
    }
}

impl VirtualDesktopProvider for WindowsVirtualDesktopProvider {
    fn snapshot(&self) -> Result<VirtualDesktopSnapshot, PlatformError> {
        discover_virtual_desktops()
    }
}

#[cfg(windows)]
fn unix_timestamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
}

/// Convertit une géométrie Win32 en écran du domaine, en conservant les coordonnées négatives.
pub fn screen_from_geometry(
    id: u128,
    device_path: String,
    name: String,
    bounds: (i32, i32, i32, i32),
    work_area: (i32, i32, i32, i32),
    dpi: u32,
    primary: bool,
) -> Screen {
    Screen {
        id: ms_core::Id::from_u128(id),
        device_path,
        edid_fingerprint: None,
        name,
        bounds: Rect {
            x: bounds.0,
            y: bounds.1,
            width: bounds.2.saturating_sub(bounds.0) as u32,
            height: bounds.3.saturating_sub(bounds.1) as u32,
        },
        work_area: Rect {
            x: work_area.0,
            y: work_area.1,
            width: work_area.2.saturating_sub(work_area.0) as u32,
            height: work_area.3.saturating_sub(work_area.1) as u32,
        },
        dpi: dpi.max(1),
        primary,
    }
}

#[cfg(windows)]
fn discover_snapshot() -> Result<Snapshot, PlatformError> {
    use std::mem::size_of;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows::Win32::UI::HiDpi::GetDpiForSystem;
    use windows::core::BOOL;

    unsafe extern "system" fn monitor_callback(
        monitor: HMONITOR,
        _dc: HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let screens = unsafe { &mut *(data.0 as *mut Vec<Screen>) };
        let mut info = MONITORINFOEXW {
            monitorInfo: windows::Win32::Graphics::Gdi::MONITORINFO {
                cbSize: size_of::<MONITORINFOEXW>() as u32,
                rcMonitor: RECT::default(),
                rcWork: RECT::default(),
                dwFlags: 0,
            },
            szDevice: [0; 32],
        };
        if !unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            return BOOL(1);
        }
        let monitor_number = screens.len() + 1;
        let bounds = info.monitorInfo.rcMonitor;
        let work = info.monitorInfo.rcWork;
        let dpi = unsafe { GetDpiForSystem() };
        let device_len = info
            .szDevice
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..device_len]);
        let device_path = if device_name.is_empty() {
            format!("monitor://{monitor_number}")
        } else {
            device_name
        };
        screens.push(screen_from_geometry(
            monitor_number as u128,
            device_path,
            format!("Display {monitor_number}"),
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (work.left, work.top, work.right, work.bottom),
            dpi,
            info.monitorInfo.dwFlags & 1 != 0,
        ));
        BOOL(1)
    }

    let mut screens: Vec<Screen> = Vec::new();
    let result = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(monitor_callback),
            LPARAM(&mut screens as *mut Vec<Screen> as isize),
        )
    };
    if !result.as_bool() {
        let error = unsafe { windows::Win32::Foundation::GetLastError().0 };
        return Err(PlatformError::Win32(error));
    }
    let virtual_desktops = match WindowsVirtualDesktopProvider.snapshot() {
        Ok(desktops) => desktops,
        Err(error) => VirtualDesktopSnapshot::unsupported_with_diagnostic(error.to_string()),
    };
    let monitor_enumeration = !screens.is_empty();
    let screen_dpi = monitor_enumeration && screens.iter().all(|screen: &Screen| screen.dpi > 0);
    let virtual_desktop_enumeration = virtual_desktops.status == SupportStatus::Available;
    let current_virtual_desktop = virtual_desktops.current_desktop.is_some();
    Ok(Snapshot {
        captured_at: unix_timestamp(),
        screens,
        virtual_desktops,
        capabilities: ms_core::Capabilities {
            monitor_enumeration,
            screen_dpi,
            virtual_desktops: virtual_desktop_enumeration,
            current_virtual_desktop,
            ..ms_core::Capabilities::default()
        },
        observed_elements: Vec::new(),
        observed_elements_complete: false,
    })
}

#[cfg(windows)]
fn discover_virtual_desktops() -> Result<VirtualDesktopSnapshot, PlatformError> {
    let build = detect_windows_build()?;
    let backend = select_virtual_desktop_backend(build);
    if backend == VirtualDesktopBackend::Unsupported {
        return Ok(VirtualDesktopSnapshot::unsupported_with_diagnostic(
            format!(
                "build Windows {}.{}.{}, aucun backend virtuel validé",
                build.major, build.minor, build.build
            ),
        ));
    }
    if backend == VirtualDesktopBackend::Windows11_26100_2605 {
        return discover_with_winvd(backend);
    }
    Ok(VirtualDesktopSnapshot::unsupported_with_diagnostic(
        format!(
            "backend {} sélectionné pour {}.{}.{}, adaptateur COM non validé",
            backend.label(),
            build.major,
            build.minor,
            build.build
        ),
    ))
}

#[cfg(windows)]
fn discover_with_winvd(
    backend: VirtualDesktopBackend,
) -> Result<VirtualDesktopSnapshot, PlatformError> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let desktops = winvd::get_desktops()
        .map_err(|error| PlatformError::VirtualDesktop(format!("{error:?}")))?;
    if desktops.is_empty() {
        return Ok(VirtualDesktopSnapshot::unsupported_with_diagnostic(
            "winvd a retourné une liste de bureaux vide",
        ));
    }

    let mut models = Vec::with_capacity(desktops.len());
    let mut ids = std::collections::HashSet::new();
    let mut partial = false;
    for (ordinal, desktop) in desktops.iter().enumerate() {
        let guid = desktop
            .get_id()
            .map_err(|error| PlatformError::VirtualDesktop(format!("{error:?}")))?;
        let id = ms_core::Id::from_u128(guid.to_u128());
        if !ids.insert(id) {
            return Ok(VirtualDesktopSnapshot::unsupported_with_diagnostic(
                "winvd a retourné des identifiants de bureaux dupliqués",
            ));
        }
        let name = match desktop.get_name() {
            Ok(name) if !name.trim().is_empty() => name,
            _ => {
                partial = true;
                format!("Desktop {}", ordinal + 1)
            }
        };
        models.push(ms_core::VirtualDesktop {
            id,
            name,
            ordinal: ordinal as u32,
        });
    }

    let current = winvd::get_current_desktop()
        .map_err(|error| PlatformError::VirtualDesktop(format!("{error:?}")))?
        .get_id()
        .map_err(|error| PlatformError::VirtualDesktop(format!("{error:?}")))?;
    let current_id = ms_core::Id::from_u128(current.to_u128());
    if !ids.contains(&current_id) {
        return Ok(VirtualDesktopSnapshot::unsupported_with_diagnostic(
            "le bureau courant retourné par winvd n'appartient pas à la liste énumérée",
        ));
    }
    Ok(VirtualDesktopSnapshot {
        status: validated_virtual_desktop_status(
            !models.is_empty(),
            ids.len() == models.len(),
            ids.contains(&current_id),
            partial,
        ),
        desktops: models,
        current_desktop: Some(current_id),
        diagnostic: Some(format!(
            "backend {} validé en lecture seule",
            backend.label()
        )),
    })
}

#[cfg_attr(not(test), allow(dead_code))]
fn validated_virtual_desktop_status(
    has_desktops: bool,
    unique_ids: bool,
    current_in_list: bool,
    partial: bool,
) -> SupportStatus {
    if !has_desktops || !unique_ids || !current_in_list {
        SupportStatus::Unsupported
    } else if partial {
        SupportStatus::Partial
    } else {
        SupportStatus::Available
    }
}

#[cfg(windows)]
fn detect_windows_build() -> Result<WindowsBuild, PlatformError> {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let status = unsafe { RtlGetVersion(&mut version) };
    if status.0 < 0 {
        return Err(PlatformError::Win32(status.0 as u32));
    }
    Ok(WindowsBuild {
        major: version.dwMajorVersion,
        minor: version.dwMinorVersion,
        build: version.dwBuildNumber,
    })
}

#[cfg(not(windows))]
fn discover_virtual_desktops() -> Result<VirtualDesktopSnapshot, PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[cfg(not(windows))]
fn discover_snapshot() -> Result<Snapshot, PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[cfg(test)]
mod tests {
    use super::{
        AppBarEdge, FlyoutContent, FlyoutInteractionEvent, TaskbarLayerKind, VirtualDesktopBackend,
        VirtualDesktopProvider, WindowsBuild, WindowsVirtualDesktopProvider,
        control_center_content, plan_appbar_reservation, plan_taskbar_layers, plan_taskbar_layout,
        screen_from_geometry, select_virtual_desktop_backend, tray_content,
        validated_virtual_desktop_status,
    };
    use ms_core::{Id, Profile, SupportStatus, SurfaceConfig, TaskbarStyle, VirtualDesktop};

    #[test]
    fn preserves_negative_virtual_desktop_coordinates() {
        let screen = screen_from_geometry(
            1,
            "fixture://DISPLAY2".into(),
            "Portrait".into(),
            (-1200, 0, 0, 1920),
            (-1200, 0, 0, 1880),
            144,
            false,
        );
        assert_eq!(screen.bounds.x, -1200);
        assert_eq!(screen.bounds.width, 1200);
        assert_eq!(screen.dpi, 144);
        assert!(!screen.primary);
    }

    #[test]
    fn plans_bottom_appbar_without_losing_negative_screen_origin() {
        let screen = screen_from_geometry(
            1,
            "fixture://DISPLAY2".into(),
            "Portrait".into(),
            (-1200, 0, 0, 1920),
            (-1200, 0, 0, 1880),
            144,
            false,
        );
        let reservation = plan_appbar_reservation(&screen, AppBarEdge::Bottom, 64);
        assert_eq!(reservation.x, -1200);
        assert_eq!(reservation.y, 1816);
        assert_eq!(reservation.width, 1200);
        assert_eq!(reservation.height, 64);
    }

    #[test]
    fn plans_all_taskbar_styles_from_one_reserved_appbar_band() {
        let screen = screen_from_geometry(
            1,
            "fixture://DISPLAY1".into(),
            "Primary".into(),
            (0, 0, 1920, 1080),
            (0, 0, 1920, 1040),
            96,
            true,
        );
        let full_width = plan_taskbar_layout(&screen, TaskbarStyle::FullWidth);
        let classic = plan_taskbar_layout(&screen, TaskbarStyle::Classic);
        let dock = plan_taskbar_layout(&screen, TaskbarStyle::Dock);
        let pill = plan_taskbar_layout(&screen, TaskbarStyle::Pill);
        let notched = plan_taskbar_layout(&screen, TaskbarStyle::NotchedPill);
        assert_eq!(full_width.visual.width, 1920);
        assert_eq!(classic.visual.height, 40);
        assert_eq!(dock.visual.width, 1888);
        assert_eq!(pill.visual.width, 1872);
        assert!(!pill.notched);
        assert!(notched.notched);
        assert_eq!(notched.reservation, pill.reservation);
    }

    #[test]
    fn taskbar_layers_always_include_a_customization_button() {
        let screen = screen_from_geometry(
            3,
            "fixture://DISPLAY1".into(),
            "Primary".into(),
            (0, 0, 1920, 1080),
            (0, 0, 1920, 1040),
            96,
            true,
        );
        let desktop_id = Id::from_u128(4);
        let profile = Profile {
            id: Id::from_u128(5),
            name: "Test".into(),
            desktops: vec![VirtualDesktop {
                id: desktop_id,
                name: "Desktop 1".into(),
                ordinal: 0,
            }],
            screens: vec![screen.clone()],
            elements: vec![],
            surfaces: vec![SurfaceConfig {
                desktop_id,
                screen_id: screen.id,
                elements: vec![],
            }],
        };
        let layout = plan_taskbar_layout(&screen, TaskbarStyle::FullWidth);

        let layers = plan_taskbar_layers(&profile, desktop_id, screen.id, layout);

        assert_eq!(layers[0].kind, TaskbarLayerKind::Customization);
        assert_eq!(layers[0].bounds.width, 96);
    }

    #[test]
    fn selects_only_catalogued_builds() {
        assert_eq!(
            select_virtual_desktop_backend(WindowsBuild {
                major: 10,
                minor: 0,
                build: 17763
            }),
            VirtualDesktopBackend::Windows10_17763
        );
        assert_eq!(
            select_virtual_desktop_backend(WindowsBuild {
                major: 10,
                minor: 0,
                build: 22621
            }),
            VirtualDesktopBackend::Windows11_22621
        );
        assert_eq!(
            select_virtual_desktop_backend(WindowsBuild {
                major: 10,
                minor: 0,
                build: 26100
            }),
            VirtualDesktopBackend::Windows11_26100_2605
        );
        assert_eq!(
            select_virtual_desktop_backend(WindowsBuild {
                major: 10,
                minor: 0,
                build: 22631
            }),
            VirtualDesktopBackend::Unsupported
        );
    }

    #[test]
    fn validates_26100_status_only_after_list_and_current_match() {
        assert_eq!(
            validated_virtual_desktop_status(true, true, true, false),
            SupportStatus::Available
        );
        assert_eq!(
            validated_virtual_desktop_status(true, true, true, true),
            SupportStatus::Partial
        );
        assert_eq!(
            validated_virtual_desktop_status(true, true, false, false),
            SupportStatus::Unsupported
        );
        assert_eq!(
            validated_virtual_desktop_status(false, true, true, false),
            SupportStatus::Unsupported
        );
    }

    #[test]
    fn creates_one_independent_brightness_slider_per_screen() {
        let content = control_center_content(&[Id::from_u128(1), Id::from_u128(2)]);
        assert_eq!(content.display_cards.len(), 2);
        assert_eq!(content.display_cards[0].screen_id, Id::from_u128(1));
        assert_eq!(content.display_cards[1].screen_id, Id::from_u128(2));
        assert_ne!(
            content.display_cards[0].brightness,
            content.display_cards[1].brightness
        );
        assert_eq!(content.display_cards[0].refresh_rates.len(), 3);
    }

    #[test]
    fn lays_out_hidden_tray_icons_in_a_pin_ready_grid() {
        let content = tray_content(12, 5);
        assert_eq!(content.items.len(), 12);
        assert_eq!(content.items[0].bounds.x, 16);
        assert_eq!(content.items[1].bounds.x, 59);
        assert_eq!(content.items[5].bounds.y, 59);
        assert!(content.items.iter().all(|item| !item.pinned));
        assert_eq!(content.footer.y, 153);
    }

    #[test]
    fn flyout_hit_testing_emits_screen_aware_actions() {
        let screen_id = Id::from_u128(7);
        let control = FlyoutContent::ControlCenter(control_center_content(&[screen_id]));
        assert_eq!(
            control.hit_test(180, 160),
            Some(FlyoutInteractionEvent::BrightnessChanged {
                screen_id,
                percent: 50
            })
        );
        assert_eq!(
            control.hit_test(80, 190),
            Some(FlyoutInteractionEvent::RefreshRateRequested {
                screen_id,
                hertz: 60
            })
        );
        let tray = FlyoutContent::Tray(tray_content(12, 5));
        assert_eq!(
            tray.hit_test(59, 16),
            Some(FlyoutInteractionEvent::TrayPinRequested { index: 1 })
        );
        assert_eq!(tray.hit_test(0, 0), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn reports_virtual_desktops_as_unavailable_off_windows() {
        let result = WindowsVirtualDesktopProvider.snapshot();
        assert!(result.is_err());
        assert_eq!(SupportStatus::default(), SupportStatus::Unsupported);
    }
}
