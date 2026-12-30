//! Renderer Windows réel pour la scène de configuration MultiShell-One.
//!
//! Interface moderne sans sidebar :
//! - Header compact (emplacement logo à gauche, boutons Réglages / Statut à droite)
//! - Bandeau horizontal des bureaux virtuels Windows 11
//! - Aperçu côte à côte de tous les écrans avec fond d'écran réel (cache WIC)
//! - Menu de personnalisation au clic droit sur Start, Taskbar, Pills ou Tray.

use thiserror::Error;

#[cfg(windows)]
mod d2d;

#[cfg(windows)]
pub use d2d::{D2dError, D2dPreviewCanvas, D2dRenderMode};

#[derive(Debug, Error)]
pub enum RendererError {
    #[error("le renderer Settings Windows n'est disponible que sur Windows")]
    UnsupportedHost,
    #[error("impossible de construire le preview Settings pour la sélection courante")]
    PreviewUnavailable,
    #[cfg(windows)]
    #[error("la création de la fenêtre Settings a échoué (code {0})")]
    Win32(u32),
}

#[cfg(windows)]
mod windows_renderer {
    use super::RendererError;
    use ms_core::{
        Element, ElementKind, Id, Profile, Rect, Screen, Snapshot, SurfaceConfig, TaskbarStyle,
    };
    use ms_ui::{
        PreviewDrawCommand, PreviewModel, PreviewRenderScene, Rgba, SettingsNavigation,
    };
    use std::collections::BTreeMap;
    use windows::Win32::Foundation::{
        COLORREF, GENERIC_READ, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateCompatibleDC, CreateDIBSection,
        CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, EndPaint, FillRect, FrameRect, HALFTONE, HBITMAP, HDC, HFONT, HGDIOBJ,
        InvalidateRect, PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY, SelectObject, SetBkMode,
        SetStretchBltMode, SetTextColor, SetWindowRgn, StretchBlt, TRANSPARENT, TextOutW,
        UpdateWindow,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource,
        IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
        WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetClientRect, GetParent, GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MSG, PM_REMOVE,
        PeekMessageW, RegisterClassW, SPI_GETDESKWALLPAPER, SW_HIDE, SW_SHOW, SWP_NOACTIVATE,
        SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW,
        WINDOW_EX_STYLE, WM_CLOSE, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_NCDESTROY, WM_PAINT,
        WM_RBUTTONDOWN, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_OVERLAPPEDWINDOW,
        WS_VISIBLE,
    };
    use windows::core::PCWSTR;

    const CLASS_NAME: &[u16] = &[
        b'M' as u16,
        b'S' as u16,
        b'O' as u16,
        b'_' as u16,
        b'S' as u16,
        b'e' as u16,
        b't' as u16,
        b't' as u16,
        b'i' as u16,
        b'n' as u16,
        b'g' as u16,
        b's' as u16,
        b'P' as u16,
        b'r' as u16,
        b'e' as u16,
        b'v' as u16,
        b'i' as u16,
        b'e' as u16,
        b'w' as u16,
        0,
    ];
    const WINDOW_TITLE: &[u16] = &[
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
        b'-' as u16,
        b'O' as u16,
        b'n' as u16,
        b'e' as u16,
        b' ' as u16,
        b'-' as u16,
        b' ' as u16,
        b'C' as u16,
        b'o' as u16,
        b'n' as u16,
        b'f' as u16,
        b'i' as u16,
        b'g' as u16,
        b'u' as u16,
        b'r' as u16,
        b'a' as u16,
        b't' as u16,
        b'i' as u16,
        b'o' as u16,
        b'n' as u16,
        0,
    ];
    const PREVIEW_CLASS: &[u16] = &[
        b'M' as u16,
        b'S' as u16,
        b'O' as u16,
        b'_' as u16,
        b'D' as u16,
        b'2' as u16,
        b'D' as u16,
        b'P' as u16,
        b'r' as u16,
        b'e' as u16,
        b'v' as u16,
        b'i' as u16,
        b'e' as u16,
        b'w' as u16,
        0,
    ];

    // Palette sombre moderne
    const BG_CANVAS: Rgba = Rgba(11, 17, 32, 255); // #0B1120
    const BG_HEADER: Rgba = Rgba(17, 24, 39, 255); // #111827
    const BG_CARD: Rgba = Rgba(24, 33, 52, 255); // #182134
    const BG_CARD_ACTIVE: Rgba = Rgba(30, 46, 74, 255); // #1E2E4A
    const BG_PILL: Rgba = Rgba(30, 41, 59, 255); // #1E293B
    const BORDER_SUBTLE: Rgba = Rgba(51, 65, 85, 255); // #334155
    const ACCENT: Rgba = Rgba(56, 189, 248, 255); // #38BDF8
    const TEXT_PRIMARY: Rgba = Rgba(241, 245, 249, 255); // #F1F5F9
    const TEXT_MUTED: Rgba = Rgba(148, 163, 184, 255); // #94A3B8

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum HeaderPanel {
        Settings,
        Status,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum ContextTarget {
        Taskbar,
        Tray,
        Pills,
        Start,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum CustomTarget {
        Wallpaper,
        Taskbar,
        Start,
        Pills,
        Tray,
    }

    #[derive(Debug, Clone)]
    struct ContextMenuState {
        target: ContextTarget,
        x: i32,
        y: i32,
    }

    #[derive(Debug, Clone, Copy)]
    struct CustomPanelState {
        target: CustomTarget,
        screen_id: Id,
        desktop_id: Id,
    }

    #[derive(Debug, Clone)]
    struct ElementPrefs {
        taskbar_enabled: bool,
        taskbar_style: TaskbarStyle,
        taskbar_length_pct: u32,
        taskbar_height_px: u32,
        taskbar_icon_size: u32,
        start_enabled: bool,
        start_compact: bool,
        pills_enabled: bool,
        tray_enabled: bool,
        tray_show_date: bool,
        tray_show_time: bool,
        tray_24h: bool,
        tray_hidden_zone: bool,
        pill_weather: bool,
        pill_media: bool,
        pill_stats: bool,
        pill_network: bool,
    }

    impl Default for ElementPrefs {
        fn default() -> Self {
            Self {
                taskbar_enabled: true,
                taskbar_style: TaskbarStyle::Dock,
                taskbar_length_pct: 58,
                taskbar_height_px: 44,
                taskbar_icon_size: 22,
                start_enabled: true,
                start_compact: true,
                pills_enabled: true,
                tray_enabled: true,
                tray_show_date: true,
                tray_show_time: true,
                tray_24h: true,
                tray_hidden_zone: true,
                pill_weather: true,
                pill_media: true,
                pill_stats: false,
                pill_network: true,
            }
        }
    }

    #[derive(Debug, Clone)]
    struct ScreenInfo {
        id: Id,
        name: String,
        width: u32,
        height: u32,
    }

    #[derive(Debug, Clone)]
    struct PanelDisplay {
        desktop_id: Id,
        desktop_name: String,
        desktop_options: Vec<(Id, String)>,
        desktop_wallpapers: Vec<(Id, Option<String>)>,
        screen_id: Id,
        screens: Vec<ScreenInfo>,
        prefs: ElementPrefs,
        screen_prefs: BTreeMap<Id, ElementPrefs>,
        screen_wallpapers: BTreeMap<Id, Option<String>>,
        wallpaper_path: Option<String>,
        custom_panel: Option<CustomPanelState>,
        header_panel: Option<HeaderPanel>,
        virtual_desktop_status: String,
        pinned_note: String,
        has_pending_changes: bool,
        preview_scene: PreviewRenderScene,
    }

    struct CachedBitmap {
        bitmap: HBITMAP,
        size: (i32, i32),
        last_use: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum PreviewElementKind {
        Start,
        Taskbar,
        Pills,
        Tray,
    }

    struct PreviewElementState {
        canvas: Option<super::D2dPreviewCanvas>,
        scene: PreviewRenderScene,
        origin_x: i32,
        origin_y: i32,
    }

    struct WindowState {
        display: PanelDisplay,
        preview_elements: Vec<(PreviewElementKind, Id, HWND)>,
        wallpaper_path: Option<String>,
        click: Option<(i32, i32)>,
        right_click: Option<(i32, i32)>,
        wallpaper_cache: BTreeMap<String, CachedBitmap>,
        cache_tick: u64,
        logo_bitmap: Option<HBITMAP>,
        logo_size: (i32, i32),
        font_title: HFONT,
        font_ui: HFONT,
        font_small: HFONT,
    }

    impl Drop for WindowState {
        fn drop(&mut self) {
            unsafe {
                for (_, entry) in self.wallpaper_cache.iter() {
                    let _ = DeleteObject(HGDIOBJ(entry.bitmap.0));
                }
                self.wallpaper_cache.clear();
                if let Some(bitmap) = self.logo_bitmap.take() {
                    let _ = DeleteObject(HGDIOBJ(bitmap.0));
                }
                if !self.font_title.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(self.font_title.0));
                }
                if !self.font_ui.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(self.font_ui.0));
                }
                if !self.font_small.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(self.font_small.0));
                }
            }
        }
    }

    pub struct SettingsPreviewWindow {
        hwnd: HWND,
    }

    impl SettingsPreviewWindow {
        fn create(display: PanelDisplay, width: u32, height: u32) -> Result<Self, RendererError> {
            let window_class = WNDCLASSW {
                lpfnWndProc: Some(settings_wnd_proc),
                hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
                lpszClassName: PCWSTR(CLASS_NAME.as_ptr()),
                ..Default::default()
            };
            unsafe {
                let _ = RegisterClassW(&window_class);
                let preview_class = WNDCLASSW {
                    lpfnWndProc: Some(preview_wnd_proc),
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    lpszClassName: PCWSTR(PREVIEW_CLASS.as_ptr()),
                    ..Default::default()
                };
                let _ = RegisterClassW(&preview_class);
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(CLASS_NAME.as_ptr()),
                    PCWSTR(WINDOW_TITLE.as_ptr()),
                    WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                    0,
                    0,
                    width.max(1) as i32,
                    height.max(1) as i32,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .map_err(|error| RendererError::Win32(error.code().0 as u32))?;

            let wallpaper_path = display.wallpaper_path.clone();
            let logo_candidates = ["logo Multishell One.png", "logo.png", "logo.bmp"];
            let (logo_bitmap, logo_size) = logo_candidates
                .iter()
                .find_map(|name| unsafe { load_wic_bitmap(name, 256) })
                .map(|(bmp, w, h)| (Some(bmp), (w, h)))
                .unwrap_or((None, (0, 0)));

            let mut wallpaper_cache = BTreeMap::new();
            let mut cache_tick = 0u64;
            let mut needed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            if let Some(p) = wallpaper_path.clone().filter(|p| !p.is_empty()) {
                needed.insert(p);
            }
            for (_, p) in display.screen_wallpapers.iter() {
                if let Some(p) = p.clone().filter(|p| !p.is_empty()) {
                    needed.insert(p);
                }
            }
            for (_, p) in display.desktop_wallpapers.iter() {
                if let Some(p) = p.clone().filter(|p| !p.is_empty()) {
                    needed.insert(p);
                }
            }
            for p in &needed {
                unsafe {
                    ensure_wallpaper_cached(&mut wallpaper_cache, &mut cache_tick, p);
                }
            }
            unsafe {
                prune_wallpaper_cache(&mut wallpaper_cache, &needed);
            }

            let state = Box::new(WindowState {
                display,
                preview_elements: Vec::new(),
                wallpaper_path,
                click: None,
                right_click: None,
                wallpaper_cache,
                cache_tick,
                logo_bitmap,
                logo_size,
                font_title: unsafe { make_font(18, 600) },
                font_ui: unsafe { make_font(14, 500) },
                font_small: unsafe { make_font(12, 400) },
            });
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            }
            Ok(Self { hwnd })
        }

        pub fn hwnd(&self) -> HWND {
            self.hwnd
        }

        pub fn show(&self) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
        }

        pub fn hide(&self) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }

        pub fn set_position(&self, x: i32, y: i32, width: u32, height: u32) {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    x,
                    y,
                    width.max(1) as i32,
                    height.max(1) as i32,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }

        fn update_display(&mut self, display: PanelDisplay) {
            let state = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WindowState;
            if state.is_null() {
                return;
            }
            unsafe {
                (*state).wallpaper_path = display.wallpaper_path.clone();

                let mut needed: std::collections::BTreeSet<String> =
                    std::collections::BTreeSet::new();
                if let Some(p) = (*state).wallpaper_path.clone().filter(|p| !p.is_empty()) {
                    needed.insert(p);
                }
                for (_, p) in display.screen_wallpapers.iter() {
                    if let Some(p) = p.clone().filter(|p| !p.is_empty()) {
                        needed.insert(p);
                    }
                }
                for (_, p) in display.desktop_wallpapers.iter() {
                    if let Some(p) = p.clone().filter(|p| !p.is_empty()) {
                        needed.insert(p);
                    }
                }

                for p in &needed {
                    ensure_wallpaper_cached(
                        &mut (*state).wallpaper_cache,
                        &mut (*state).cache_tick,
                        p,
                    );
                }
                prune_wallpaper_cache(&mut (*state).wallpaper_cache, &needed);

                (*state).display = display;
                sync_preview_elements(self.hwnd, &mut *state);
                let _ = InvalidateRect(Some(self.hwnd), None, false);
                let _ = UpdateWindow(self.hwnd);
            }
        }

        pub fn take_click(&mut self) -> Option<(i32, i32)> {
            let state = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WindowState;
            if state.is_null() {
                return None;
            }
            unsafe { (*state).click.take() }
        }

        pub fn take_right_click(&mut self) -> Option<(i32, i32)> {
            let state = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WindowState;
            if state.is_null() {
                return None;
            }
            unsafe { (*state).right_click.take() }
        }

        pub fn client_size(&self) -> (u32, u32) {
            let mut client = RECT::default();
            unsafe {
                let _ = GetClientRect(self.hwnd, &mut client);
            }
            (
                (client.right - client.left).max(1) as u32,
                (client.bottom - client.top).max(1) as u32,
            )
        }
    }

    impl Drop for SettingsPreviewWindow {
        fn drop(&mut self) {
            let state = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WindowState;
            if !state.is_null() {
                unsafe {
                    SetWindowLongPtrW(hwnd_or_self(self.hwnd), GWLP_USERDATA, 0);
                    drop(Box::from_raw(state));
                }
            }
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }

    fn hwnd_or_self(hwnd: HWND) -> HWND {
        hwnd
    }

    #[derive(Debug, Clone, Copy)]
    struct PanelLayout {
        header: Rect,
        logo_slot: Rect,
        btn_apply: Rect,
        btn_settings: Rect,
        btn_status: Rect,
        preview_area: Rect,
    }

    fn preview_element_kind(command: &PreviewDrawCommand) -> Option<PreviewElementKind> {
        match command {
            PreviewDrawCommand::Start { .. } => Some(PreviewElementKind::Start),
            PreviewDrawCommand::Taskbar { .. } => Some(PreviewElementKind::Taskbar),
            PreviewDrawCommand::Pills { .. } => Some(PreviewElementKind::Pills),
            PreviewDrawCommand::Tray { .. } => Some(PreviewElementKind::Tray),
            _ => None,
        }
    }

    fn command_screen_bounds(command: &PreviewDrawCommand) -> Option<(Id, Rect)> {
        match command {
            PreviewDrawCommand::Taskbar {
                screen_id, bounds, ..
            }
            | PreviewDrawCommand::Start {
                screen_id, bounds, ..
            }
            | PreviewDrawCommand::Pills {
                screen_id, bounds, ..
            }
            | PreviewDrawCommand::Tray {
                screen_id, bounds, ..
            }
            | PreviewDrawCommand::SelectionHalo { screen_id, bounds } => Some((*screen_id, *bounds)),
            _ => None,
        }
    }

    struct DesiredPreviewElement {
        kind: PreviewElementKind,
        screen_id: Id,
        bounds: Rect,
        radius: i32,
        commands: Vec<PreviewDrawCommand>,
    }

    fn shift_rect(rect: Rect, dx: i32, dy: i32) -> Rect {
        Rect {
            x: rect.x + dx,
            y: rect.y + dy,
            width: rect.width,
            height: rect.height,
        }
    }

    fn translate_command(command: &PreviewDrawCommand, dx: i32, dy: i32) -> PreviewDrawCommand {
        match command {
            PreviewDrawCommand::Taskbar {
                screen_id,
                bounds,
                style,
                geometry,
                icons,
            } => PreviewDrawCommand::Taskbar {
                screen_id: *screen_id,
                bounds: shift_rect(*bounds, dx, dy),
                style: style.clone(),
                geometry: geometry.clone(),
                icons: icons.clone(),
            },
            PreviewDrawCommand::Start {
                screen_id,
                bounds,
                enabled,
                compact,
            } => PreviewDrawCommand::Start {
                screen_id: *screen_id,
                bounds: shift_rect(*bounds, dx, dy),
                enabled: *enabled,
                compact: *compact,
            },
            PreviewDrawCommand::Pills {
                screen_id,
                bounds,
                enabled,
                items,
            } => PreviewDrawCommand::Pills {
                screen_id: *screen_id,
                bounds: shift_rect(*bounds, dx, dy),
                enabled: *enabled,
                items: items.clone(),
            },
            PreviewDrawCommand::Tray {
                screen_id,
                bounds,
                enabled,
                show_time,
                show_date,
                hidden_zone,
            } => PreviewDrawCommand::Tray {
                screen_id: *screen_id,
                bounds: shift_rect(*bounds, dx, dy),
                enabled: *enabled,
                show_time: *show_time,
                show_date: *show_date,
                hidden_zone: *hidden_zone,
            },
            PreviewDrawCommand::SurfaceZone {
                screen_id,
                kind,
                bounds,
                fill,
            } => PreviewDrawCommand::SurfaceZone {
                screen_id: *screen_id,
                kind: *kind,
                bounds: shift_rect(*bounds, dx, dy),
                fill: *fill,
            },
            PreviewDrawCommand::SelectionHalo { screen_id, bounds } => {
                PreviewDrawCommand::SelectionHalo {
                    screen_id: *screen_id,
                    bounds: shift_rect(*bounds, dx, dy),
                }
            }
            PreviewDrawCommand::Wallpaper {
                screen_id,
                bounds,
                source,
                fallback,
            } => PreviewDrawCommand::Wallpaper {
                screen_id: *screen_id,
                bounds: shift_rect(*bounds, dx, dy),
                source: source.clone(),
                fallback: *fallback,
            },
        }
    }

    fn preview_element_radius(command: &PreviewDrawCommand, height: u32) -> i32 {
        match command {
            PreviewDrawCommand::Taskbar {
                style, geometry, ..
            } => match style {
                TaskbarStyle::FullWidth | TaskbarStyle::Classic => 0,
                _ => geometry.layout.corner_radius as i32,
            },
            _ => (height as i32 / 2).min(14),
        }
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn sync_preview_elements(parent: HWND, state: &mut WindowState) {
        let desktop_id = state.display.preview_scene.desktop_id;
        let commands = &state.display.preview_scene.commands;
        let mut desired: Vec<DesiredPreviewElement> = Vec::new();
        for command in commands {
            let Some(kind) = preview_element_kind(command) else {
                continue;
            };
            let Some((screen_id, bounds)) = command_screen_bounds(command) else {
                continue;
            };
            if let Some(entry) = desired
                .iter_mut()
                .find(|entry| entry.kind == kind && entry.screen_id == screen_id)
            {
                entry
                    .commands
                    .push(translate_command(command, -bounds.x, -bounds.y));
                continue;
            }
            let mut scene_commands = vec![translate_command(command, -bounds.x, -bounds.y)];
            if let Some(halo) = commands.iter().find(|other| {
                matches!(
                    other,
                    PreviewDrawCommand::SelectionHalo { screen_id: hs, bounds: hb }
                        if *hs == screen_id && *hb == bounds
                )
            }) {
                scene_commands.push(translate_command(halo, -bounds.x, -bounds.y));
            }
            desired.push(DesiredPreviewElement {
                kind,
                screen_id,
                bounds,
                radius: preview_element_radius(command, bounds.height),
                commands: scene_commands,
            });
        }

        let mut alive: Vec<HWND> = Vec::new();
        for element in desired {
            let x = element.bounds.x;
            let y = element.bounds.y;
            let width = element.bounds.width.max(1);
            let height = element.bounds.height.max(1);
            let scene = PreviewRenderScene {
                desktop_id,
                commands: element.commands,
            };
            let existing = state
                .preview_elements
                .iter()
                .find(|(k, s, _)| *k == element.kind && *s == element.screen_id)
                .map(|(_, _, hwnd)| *hwnd);
            if let Some(hwnd) = existing {
                let child = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PreviewElementState;
                if !child.is_null() {
                    (*child).scene = scene;
                    (*child).origin_x = x;
                    (*child).origin_y = y;
                    if let Some(canvas) = (*child).canvas.as_mut() {
                        let _ = canvas.resize(width, height);
                    }
                }
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    x,
                    y,
                    width as i32,
                    height as i32,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                apply_preview_region(hwnd, width, height, element.radius);
                let _ = InvalidateRect(Some(hwnd), None, false);
                alive.push(hwnd);
            } else if let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0x00000020),
                PCWSTR(PREVIEW_CLASS.as_ptr()),
                PCWSTR([0u16].as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                x,
                y,
                width as i32,
                height as i32,
                Some(parent),
                None,
                None,
                None,
            ) {
                apply_preview_region(hwnd, width, height, element.radius);
                let canvas = super::D2dPreviewCanvas::create(hwnd, width, height).ok();
                let child = Box::new(PreviewElementState {
                    canvas,
                    scene,
                    origin_x: x,
                    origin_y: y,
                });
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(child) as isize);
                let _ = InvalidateRect(Some(hwnd), None, false);
                state.preview_elements.push((element.kind, element.screen_id, hwnd));
                alive.push(hwnd);
            }
        }

        state.preview_elements.retain(|(_, _, hwnd)| {
            if alive.contains(hwnd) {
                true
            } else {
                let _ = DestroyWindow(*hwnd);
                false
            }
        });
    }

    unsafe fn apply_preview_region(hwnd: HWND, width: u32, height: u32, radius: i32) {
        if radius <= 0 {
            let _ = SetWindowRgn(hwnd, None, true);
            return;
        }
        let region = CreateRoundRectRgn(
            0,
            0,
            width as i32 + 1,
            height as i32 + 1,
            radius * 2,
            radius * 2,
        );
        let _ = SetWindowRgn(hwnd, Some(region), true);
    }

    impl PanelLayout {
        fn new(width: u32, height: u32) -> Self {
            Self::new_with_bottom_reserve(width, height, 0)
        }

        fn new_with_bottom_reserve(width: u32, height: u32, bottom_reserve: u32) -> Self {
            let width = width.max(820);
            let height = height.max(520);
            let header = Rect {
                x: 0,
                y: 0,
                width,
                height: 54,
            };
            let logo_slot = Rect {
                x: 18,
                y: 11,
                width: 32,
                height: 32,
            };
            let btn_status = Rect {
                x: width as i32 - 108,
                y: 11,
                width: 90,
                height: 32,
            };
            let btn_settings = Rect {
                x: btn_status.x - 108,
                y: 11,
                width: 98,
                height: 32,
            };
            let btn_apply = Rect {
                x: btn_settings.x - 108,
                y: 11,
                width: 98,
                height: 32,
            };
            let preview_area = Rect {
                x: 22,
                y: 114,
                width: width.saturating_sub(44).max(320),
                height: height.saturating_sub(134 + bottom_reserve).max(180),
            };
            Self {
                header,
                logo_slot,
                btn_apply,
                btn_settings,
                btn_status,
                preview_area,
            }
        }

        fn desktop_card(self, index: usize, count: usize) -> Rect {
            let available = self.header.width.saturating_sub(44) as i32;
            let gap = 12i32;
            let max_card_w = 210i32;
            let computed = if count > 0 {
                ((available - gap * (count as i32 - 1)) / count as i32).clamp(110, max_card_w)
            } else {
                max_card_w
            };
            Rect {
                x: 22 + index as i32 * (computed + gap),
                y: 62,
                width: computed as u32,
                height: 48,
            }
        }
    }

    #[derive(Debug, Clone, Copy)]
    struct MonitorPreviewRects {
        monitor: Rect,
        start: Rect,
        taskbar: Rect,
        pills: Rect,
        tray: Rect,
    }

    fn compute_side_by_side_monitors(
        area: Rect,
        screens: &[ScreenInfo],
        prefs_by_screen: &BTreeMap<Id, ElementPrefs>,
        fallback: &ElementPrefs,
    ) -> Vec<(Id, MonitorPreviewRects)> {
        if screens.is_empty() {
            return Vec::new();
        }
        let count = screens.len();
        let gap = 24i32;
        let label_h = 26i32;
        let avail_h = area.height.saturating_sub(label_h as u32 + 8).max(120) as f32;
        let avail_w = area
            .width
            .saturating_sub((gap * (count as i32 - 1).max(0)) as u32)
            .max(200) as f32;
        let per_w = avail_w / count as f32;

        let mut raw_sizes: Vec<(u32, u32)> = Vec::with_capacity(count);
        for screen in screens {
            let aspect = (screen.width.max(1) as f32) / (screen.height.max(1) as f32);
            let (mut w, mut h) = if per_w / avail_h > aspect {
                (avail_h * aspect, avail_h)
            } else {
                (per_w, per_w / aspect)
            };
            w = w.max(220.0);
            h = h.max(124.0);
            raw_sizes.push((w as u32, h as u32));
        }

        let total_w: i32 =
            raw_sizes.iter().map(|(w, _)| *w as i32).sum::<i32>() + gap * (count as i32 - 1).max(0);
        let mut cursor_x = area.x + (area.width as i32 - total_w) / 2;

        screens
            .iter()
            .zip(raw_sizes)
            .map(|(screen, (mon_w, mon_h))| {
                let prefs = prefs_by_screen.get(&screen.id).unwrap_or(fallback);
                let mon_y = area.y + label_h + 8;
                let monitor = Rect {
                    x: cursor_x,
                    y: mon_y,
                    width: mon_w,
                    height: mon_h,
                };
                cursor_x += mon_w as i32 + gap;

                let bar_h = prefs
                    .taskbar_height_px
                    .clamp(24, 56)
                    .min((mon_h / 5).max(20));
                let bar_y = monitor.y + monitor.height as i32 - bar_h as i32 - 8;
                let margin = 10i32;

                let start_w = if prefs.start_compact {
                    bar_h.max(28)
                } else {
                    (bar_h + 36).min(mon_w / 5)
                };
                let start = Rect {
                    x: monitor.x + margin,
                    y: bar_y,
                    width: start_w,
                    height: bar_h,
                };

                let tray_w = 106u32.min(mon_w / 4).max(48);
                let tray = Rect {
                    x: monitor.x + monitor.width as i32 - margin - tray_w as i32,
                    y: bar_y,
                    width: tray_w,
                    height: bar_h,
                };

                let pills_w = 106u32.min(mon_w / 4).max(48);
                let pills = Rect {
                    x: tray.x - 8 - pills_w as i32,
                    y: bar_y,
                    width: pills_w,
                    height: bar_h,
                };

                let min_tb_x = start.x + start.width as i32 + 8;
                let max_tb_x = pills.x - 8;
                let max_tb_w = (max_tb_x - min_tb_x).max(60) as u32;
                let desired_tb_w = (monitor.width * prefs.taskbar_length_pct) / 100;
                let tb_w = desired_tb_w.clamp(80.min(max_tb_w), max_tb_w);
                let tb_x = (monitor.x + (monitor.width as i32 - tb_w as i32) / 2)
                    .max(min_tb_x)
                    .min(max_tb_x - tb_w as i32);
                let taskbar = Rect {
                    x: tb_x,
                    y: bar_y,
                    width: tb_w,
                    height: bar_h,
                };

                (
                    screen.id,
                    MonitorPreviewRects {
                        monitor,
                        start,
                        taskbar,
                        pills,
                        tray,
                    },
                )
            })
            .collect()
    }

    pub struct SettingsPreviewController {
        profile: Profile,
        snapshot: Snapshot,
        window: SettingsPreviewWindow,
        selected_desktop_id: Id,
        selected_screen_id: Id,
        prefs: ElementPrefs,
        prefs_by_surface: BTreeMap<(Id, Id), ElementPrefs>,
        wallpaper_by_surface: BTreeMap<(Id, Id), String>,
        system_wallpaper_path: Option<String>,
        custom_panel: Option<CustomPanelState>,
        header_panel: Option<HeaderPanel>,
        last_client_size: (u32, u32),
        pending_navigation: Option<SettingsNavigation>,
        pending_apply_wallpaper: Option<(Id, Id, String)>,
        dirty: bool,
        save_pending: bool,
    }

    impl SettingsPreviewController {
        pub fn create(
            profile: Profile,
            snapshot: Snapshot,
            desktop_id: Id,
            width: u32,
            height: u32,
        ) -> Result<Self, RendererError> {
            let selected_screen_id = profile
                .screens
                .iter()
                .find(|screen| screen.primary)
                .or_else(|| profile.screens.first())
                .map(|screen| screen.id)
                .ok_or(RendererError::PreviewUnavailable)?;
            let system_wallpaper_path = read_system_wallpaper_path();
            let mut prefs_by_surface = BTreeMap::new();
            for desktop in &profile.desktops {
                for screen in &profile.screens {
                    prefs_by_surface.insert(
                        (desktop.id, screen.id),
                        preferences_for_surface(&profile, desktop.id, screen.id),
                    );
                }
            }
            let prefs = prefs_by_surface
                .get(&(desktop_id, selected_screen_id))
                .cloned()
                .unwrap_or_default();
            let initial_display = build_display(
                &profile,
                &snapshot,
                desktop_id,
                selected_screen_id,
                &prefs_by_surface,
                &BTreeMap::new(),
                None,
                None,
                system_wallpaper_path.as_deref(),
                false,
                PreviewRenderScene {
                    desktop_id,
                    commands: Vec::new(),
                },
            );
            let window = SettingsPreviewWindow::create(initial_display, width, height)?;
            let last_client_size = window.client_size();
            let mut controller = Self {
                profile,
                snapshot,
                window,
                selected_desktop_id: desktop_id,
                selected_screen_id,
                prefs,
                prefs_by_surface,
                wallpaper_by_surface: BTreeMap::new(),
                system_wallpaper_path,
                custom_panel: None,
                header_panel: None,
                last_client_size,
                pending_navigation: None,
                pending_apply_wallpaper: None,
                dirty: false,
                save_pending: false,
            };
            controller.refresh_display();
            Ok(controller)
        }

        pub fn window(&self) -> &SettingsPreviewWindow {
            &self.window
        }

        pub fn show(&self) {
            self.window.show();
        }

        pub fn pump_messages(&mut self) -> Result<bool, RendererError> {
            let mut message = MSG::default();
            loop {
                let has_message = unsafe {
                    PeekMessageW(&mut message, Some(self.window.hwnd()), 0, 0, PM_REMOVE).as_bool()
                };
                if !has_message {
                    break;
                }
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&message);
                    let _ = DispatchMessageW(&message);
                }
            }

            let mut changed = false;
            if let Some((x, y)) = self.window.take_click() {
                changed |= self.handle_click(x, y);
            }
            if let Some((x, y)) = self.window.take_right_click() {
                changed |= self.handle_right_click(x, y);
            }
            let client_size = self.window.client_size();
            if changed || client_size != self.last_client_size {
                self.last_client_size = client_size;
                self.refresh_display();
            }
            Ok(true)
        }

        pub fn take_navigation(&mut self) -> Option<SettingsNavigation> {
            self.pending_navigation.take()
        }

        pub fn take_apply_wallpaper(&mut self) -> Option<(Id, Id, String)> {
            self.pending_apply_wallpaper.take()
        }

        pub fn take_dirty_profile(&mut self) -> Option<Profile> {
            if !self.save_pending {
                return None;
            }
            self.save_pending = false;
            Some(self.profile.clone())
        }

        fn screen_infos(&self) -> Vec<ScreenInfo> {
            screen_infos_from_slice(&self.profile.screens)
        }

        fn handle_right_click(&mut self, x: i32, y: i32) -> bool {
            let client_size = self.window.client_size();
            let reserve = self
                .custom_panel
                .as_ref()
                .map(|p| custom_panel_height(p) + 28)
                .unwrap_or(0);
            let layout =
                PanelLayout::new_with_bottom_reserve(client_size.0, client_size.1, reserve);
            let screens = self.screen_infos();
            let mut prefs_map: BTreeMap<Id, ElementPrefs> = BTreeMap::new();
            for s in &screens {
                let p = self
                    .prefs_by_surface
                    .get(&(self.selected_desktop_id, s.id))
                    .cloned()
                    .unwrap_or_else(|| self.prefs.clone());
                prefs_map.insert(s.id, p);
            }
            // ensure selected screen uses current in-memory prefs
            prefs_map.insert(self.selected_screen_id, self.prefs.clone());
            let monitors = compute_side_by_side_monitors(
                layout.preview_area,
                &screens,
                &prefs_map,
                &self.prefs,
            );

            let Some((screen_id, rects)) = monitors
                .into_iter()
                .find(|(_, rects)| rects.monitor.contains(x, y))
            else {
                return self.custom_panel.take().is_some();
            };

            // switch selected screen safely (preserve current prefs)
            if screen_id != self.selected_screen_id {
                self.prefs_by_surface.insert(
                    (self.selected_desktop_id, self.selected_screen_id),
                    self.prefs.clone(),
                );
                self.selected_screen_id = screen_id;
                self.prefs = self
                    .prefs_by_surface
                    .get(&(self.selected_desktop_id, screen_id))
                    .cloned()
                    .unwrap_or_else(|| {
                        preferences_for_surface(&self.profile, self.selected_desktop_id, screen_id)
                    });
            }
            self.header_panel = None;

            let target = if rects.start.contains(x, y) {
                CustomTarget::Start
            } else if rects.pills.contains(x, y) {
                CustomTarget::Pills
            } else if rects.tray.contains(x, y) {
                CustomTarget::Tray
            } else if rects.taskbar.contains(x, y) {
                CustomTarget::Taskbar
            } else {
                CustomTarget::Wallpaper
            };

            self.custom_panel = Some(CustomPanelState {
                target,
                screen_id,
                desktop_id: self.selected_desktop_id,
            });
            true
        }

        fn handle_custom_panel_click(
            &mut self,
            x: i32,
            y: i32,
            client_w: u32,
            client_h: u32,
        ) -> Option<bool> {
            let panel = self.custom_panel?;
            let rect = custom_panel_rect(client_w, client_h, &panel);
            if !rect.contains(x, y) {
                // click outside panel: don't consume here (let other handlers decide)
                return None;
            }

            let row = ((y - rect.y - 34) / 28).max(0) as usize;
            let right_half = x > rect.x + rect.width as i32 / 2;

            // Make sure we're editing the panel's target surface
            self.selected_desktop_id = panel.desktop_id;
            self.selected_screen_id = panel.screen_id;
            self.prefs = self
                .prefs_by_surface
                .get(&(panel.desktop_id, panel.screen_id))
                .cloned()
                .unwrap_or_else(|| {
                    preferences_for_surface(&self.profile, panel.desktop_id, panel.screen_id)
                });

            match panel.target {
                CustomTarget::Taskbar => match row {
                    0 => {
                        self.prefs.taskbar_enabled = !self.prefs.taskbar_enabled;
                    }
                    1 => {
                        let styles = [
                            TaskbarStyle::Dock,
                            TaskbarStyle::Pill,
                            TaskbarStyle::NotchedPill,
                            TaskbarStyle::FullWidth,
                            TaskbarStyle::Classic,
                        ];
                        let pos = styles
                            .iter()
                            .position(|s| *s == self.prefs.taskbar_style)
                            .unwrap_or(0);
                        self.prefs.taskbar_style = styles[(pos + 1) % styles.len()].clone();
                    }
                    2 => {
                        self.prefs.taskbar_length_pct = if right_half {
                            (self.prefs.taskbar_length_pct + 5).min(100)
                        } else {
                            self.prefs.taskbar_length_pct.saturating_sub(5).max(35)
                        };
                    }
                    3 => {
                        self.prefs.taskbar_height_px = if right_half {
                            (self.prefs.taskbar_height_px + 4).min(64)
                        } else {
                            self.prefs.taskbar_height_px.saturating_sub(4).max(28)
                        };
                    }
                    4 => {
                        self.prefs.taskbar_icon_size = if right_half {
                            (self.prefs.taskbar_icon_size + 2).min(34)
                        } else {
                            self.prefs.taskbar_icon_size.saturating_sub(2).max(14)
                        };
                    }
                    _ => {
                        self.custom_panel = None;
                    }
                },
                CustomTarget::Tray => match row {
                    0 => self.prefs.tray_enabled = !self.prefs.tray_enabled,
                    1 => self.prefs.tray_show_date = !self.prefs.tray_show_date,
                    2 => self.prefs.tray_show_time = !self.prefs.tray_show_time,
                    3 => self.prefs.tray_24h = !self.prefs.tray_24h,
                    4 => self.prefs.tray_hidden_zone = !self.prefs.tray_hidden_zone,
                    _ => {
                        self.custom_panel = None;
                    }
                },
                CustomTarget::Pills => match row {
                    0 => self.prefs.pills_enabled = !self.prefs.pills_enabled,
                    1 => self.prefs.pill_weather = !self.prefs.pill_weather,
                    2 => self.prefs.pill_media = !self.prefs.pill_media,
                    3 => self.prefs.pill_stats = !self.prefs.pill_stats,
                    4 => self.prefs.pill_network = !self.prefs.pill_network,
                    _ => {
                        self.custom_panel = None;
                    }
                },
                CustomTarget::Start => match row {
                    0 => self.prefs.start_enabled = !self.prefs.start_enabled,
                    1 => self.prefs.start_compact = !self.prefs.start_compact,
                    _ => {
                        self.custom_panel = None;
                    }
                },
                CustomTarget::Wallpaper => match row {
                    0 => {
                        if let Some(path) = pick_wallpaper_file() {
                            self.wallpaper_by_surface
                                .insert((panel.desktop_id, panel.screen_id), path.clone());
                            self.upsert_wallpaper(panel.desktop_id, panel.screen_id, path);
                        }
                    }
                    1 => { /* ligne info */ }
                    _ => {
                        self.custom_panel = None;
                    }
                },
            }
            match panel.target {
                CustomTarget::Taskbar => {
                    self.upsert_taskbar_style(panel.desktop_id, panel.screen_id, self.prefs.clone())
                }
                CustomTarget::Start => self.upsert_element_enabled(
                    panel.desktop_id,
                    panel.screen_id,
                    ElementKind::StartPanel,
                    self.prefs.start_enabled,
                    Some(("start_compact".into(), self.prefs.start_compact.to_string())),
                ),
                CustomTarget::Pills => self.upsert_element_enabled(
                    panel.desktop_id,
                    panel.screen_id,
                    ElementKind::Pills,
                    self.prefs.pills_enabled,
                    None,
                ),
                CustomTarget::Tray => self.upsert_element_enabled(
                    panel.desktop_id,
                    panel.screen_id,
                    ElementKind::NotificationArea,
                    self.prefs.tray_enabled,
                    None,
                ),
                CustomTarget::Wallpaper => {}
            }
            Some(true)
        }

        fn handle_click(&mut self, x: i32, y: i32) -> bool {
            let client_size = self.window.client_size();
            let reserve = self
                .custom_panel
                .as_ref()
                .map(|p| custom_panel_height(p) + 28)
                .unwrap_or(0);
            let layout =
                PanelLayout::new_with_bottom_reserve(client_size.0, client_size.1, reserve);

            if let Some(handled) =
                self.handle_custom_panel_click(x, y, client_size.0, client_size.1)
            {
                return handled;
            }

            // Boutons du header
            if self.dirty && layout.btn_apply.contains(x, y) {
                // Appliquer les changements: appliquer le fond du bureau/écran sélectionné
                let path = self
                    .wallpaper_by_surface
                    .get(&(self.selected_desktop_id, self.selected_screen_id))
                    .cloned()
                    .or_else(|| {
                        wallpaper_path_for_surface(
                            &self.profile,
                            self.selected_desktop_id,
                            self.selected_screen_id,
                            self.system_wallpaper_path.as_deref(),
                        )
                    });
                if let Some(path) = path {
                    self.pending_apply_wallpaper =
                        Some((self.selected_desktop_id, self.selected_screen_id, path));
                }
                self.dirty = false;
                self.save_pending = true;
                return true;
            }
            if layout.btn_settings.contains(x, y) {
                self.header_panel = if self.header_panel == Some(HeaderPanel::Settings) {
                    None
                } else {
                    Some(HeaderPanel::Settings)
                };
                self.custom_panel = None;
                return true;
            }
            if layout.btn_status.contains(x, y) {
                self.header_panel = if self.header_panel == Some(HeaderPanel::Status) {
                    None
                } else {
                    Some(HeaderPanel::Status)
                };
                self.custom_panel = None;
                return true;
            }

            // Cartes bureaux virtuels
            let desktop_ids: Vec<_> = self
                .profile
                .desktops
                .iter()
                .map(|desktop| desktop.id)
                .collect();
            if let Some(desktop_id) = desktop_card_at(&layout, &desktop_ids, x, y) {
                self.prefs_by_surface.insert(
                    (self.selected_desktop_id, self.selected_screen_id),
                    self.prefs.clone(),
                );
                self.selected_desktop_id = desktop_id;
                self.prefs = self
                    .prefs_by_surface
                    .get(&(desktop_id, self.selected_screen_id))
                    .cloned()
                    .unwrap_or_else(|| {
                        preferences_for_surface(&self.profile, desktop_id, self.selected_screen_id)
                    });
                self.custom_panel = None;
                self.header_panel = None;
                return true;
            }

            // Clic gauche sur un moniteur dans l'aperçu côte à côte: sélectionne l'écran uniquement.
            let screens = self.screen_infos();
            let monitors = compute_side_by_side_monitors(
                layout.preview_area,
                &screens,
                &BTreeMap::from([(self.selected_screen_id, self.prefs.clone())]),
                &self.prefs,
            );
            if let Some((screen_id, _rects)) = monitors
                .into_iter()
                .find(|(_, rects)| rects.monitor.contains(x, y))
            {
                self.prefs_by_surface.insert(
                    (self.selected_desktop_id, self.selected_screen_id),
                    self.prefs.clone(),
                );
                self.selected_screen_id = screen_id;
                self.prefs = self
                    .prefs_by_surface
                    .get(&(self.selected_desktop_id, screen_id))
                    .cloned()
                    .unwrap_or_else(|| {
                        preferences_for_surface(&self.profile, self.selected_desktop_id, screen_id)
                    });
                self.header_panel = None;
                // left-click does not open wallpaper picker nor element actions
                self.custom_panel = None;
                return true;
            }

            if self.header_panel.take().is_some() {
                return true;
            }
            if self.custom_panel.take().is_some() {
                return true;
            }
            false
        }

        fn upsert_wallpaper(&mut self, desktop_id: Id, screen_id: Id, path: String) {
            if !self
                .profile
                .surfaces
                .iter()
                .any(|s| s.desktop_id == desktop_id && s.screen_id == screen_id)
            {
                self.profile.surfaces.push(SurfaceConfig {
                    desktop_id,
                    screen_id,
                    elements: Vec::new(),
                });
            }
            let next_id = 0x5741_4C50_1000_0000u128
                + (self.profile.surfaces.len() as u128) * 0x100
                + (self
                    .profile
                    .surfaces
                    .iter()
                    .find(|s| s.desktop_id == desktop_id && s.screen_id == screen_id)
                    .map(|s| s.elements.len() as u128)
                    .unwrap_or(0))
                + 1;
            if let Some(surface) = self
                .profile
                .surfaces
                .iter_mut()
                .find(|s| s.desktop_id == desktop_id && s.screen_id == screen_id)
            {
                if let Some(el) = surface
                    .elements
                    .iter_mut()
                    .find(|e| matches!(e.kind, ElementKind::Wallpaper))
                {
                    el.properties.insert("wallpaper_path".into(), path);
                    el.enabled = true;
                } else {
                    let mut properties = BTreeMap::new();
                    properties.insert("wallpaper_path".into(), path);
                    surface.elements.push(Element {
                        id: Id::from_u128(next_id),
                        kind: ElementKind::Wallpaper,
                        bounds: Rect {
                            x: 0,
                            y: 0,
                            width: 0,
                            height: 0,
                        },
                        enabled: true,
                        properties,
                    });
                }
            }
            self.dirty = true;
            self.save_pending = true;
        }

        fn upsert_taskbar_style(&mut self, desktop_id: Id, screen_id: Id, prefs: ElementPrefs) {
            if let Some(surface) = self
                .profile
                .surfaces
                .iter_mut()
                .find(|s| s.desktop_id == desktop_id && s.screen_id == screen_id)
            {
                if let Some(el) = surface
                    .elements
                    .iter_mut()
                    .find(|e| matches!(e.kind, ElementKind::Taskbar { .. }))
                {
                    el.kind = ElementKind::Taskbar {
                        style: prefs.taskbar_style,
                    };
                    el.enabled = prefs.taskbar_enabled;
                    el.properties.insert(
                        "taskbar_length_pct".into(),
                        prefs.taskbar_length_pct.to_string(),
                    );
                    el.properties.insert(
                        "taskbar_height_px".into(),
                        prefs.taskbar_height_px.to_string(),
                    );
                    el.properties.insert(
                        "taskbar_icon_size".into(),
                        prefs.taskbar_icon_size.to_string(),
                    );
                    self.dirty = true;
                    self.save_pending = true;
                }
            }
        }

        fn upsert_element_enabled(
            &mut self,
            desktop_id: Id,
            screen_id: Id,
            kind: ElementKind,
            enabled: bool,
            prop: Option<(String, String)>,
        ) {
            if let Some(surface) = self
                .profile
                .surfaces
                .iter_mut()
                .find(|s| s.desktop_id == desktop_id && s.screen_id == screen_id)
            {
                if let Some(el) = surface
                    .elements
                    .iter_mut()
                    .find(|e| std::mem::discriminant(&e.kind) == std::mem::discriminant(&kind))
                {
                    el.enabled = enabled;
                    if let Some((k, v)) = prop {
                        el.properties.insert(k, v);
                    }
                    self.dirty = true;
                    self.save_pending = true;
                }
            }
        }

        fn preview_scene(&self) -> PreviewRenderScene {
            let reserve = self
                .custom_panel
                .as_ref()
                .map(|panel| custom_panel_height(panel) + 28)
                .unwrap_or(0);
            let layout = PanelLayout::new_with_bottom_reserve(
                self.last_client_size.0,
                self.last_client_size.1,
                reserve,
            );
            let screens = self.screen_infos();
            let mut prefs_map: BTreeMap<Id, ElementPrefs> = BTreeMap::new();
            for s in &screens {
                let p = self
                    .prefs_by_surface
                    .get(&(self.selected_desktop_id, s.id))
                    .cloned()
                    .unwrap_or_else(|| self.prefs.clone());
                prefs_map.insert(s.id, p);
            }
            prefs_map.insert(self.selected_screen_id, self.prefs.clone());
            let monitors = compute_side_by_side_monitors(
                layout.preview_area,
                &screens,
                &prefs_map,
                &self.prefs,
            );
            let viewport = match monitors.as_slice() {
                [] => layout.preview_area,
                [(_, single)] => single.monitor,
                many => {
                    let mut left = many[0].1.monitor.x;
                    let mut top = many[0].1.monitor.y;
                    let mut right = left + many[0].1.monitor.width as i32;
                    let mut bottom = top + many[0].1.monitor.height as i32;
                    for (_, rects) in many.iter().skip(1) {
                        let m = rects.monitor;
                        left = left.min(m.x);
                        top = top.min(m.y);
                        right = right.max(m.x + m.width as i32);
                        bottom = bottom.max(m.y + m.height as i32);
                    }
                    Rect {
                        x: left,
                        y: top,
                        width: (right - left).max(1) as u32,
                        height: (bottom - top).max(1) as u32,
                    }
                }
            };
            let model = PreviewModel::default();
            model
                .desktop_preview(
                    &self.profile,
                    &self.snapshot,
                    self.selected_desktop_id,
                    viewport,
                )
                .map(|preview| model.render_scene(&self.profile, &preview))
                .unwrap_or(PreviewRenderScene {
                    desktop_id: self.selected_desktop_id,
                    commands: Vec::new(),
                })
        }

        fn refresh_display(&mut self) {
            self.prefs_by_surface.insert(
                (self.selected_desktop_id, self.selected_screen_id),
                self.prefs.clone(),
            );
            let display = build_display(
                &self.profile,
                &self.snapshot,
                self.selected_desktop_id,
                self.selected_screen_id,
                &self.prefs_by_surface,
                &self.wallpaper_by_surface,
                self.custom_panel,
                self.header_panel,
                self.system_wallpaper_path.as_deref(),
                self.dirty,
                self.preview_scene(),
            );
            self.window.update_display(display);
        }
    }

    fn screen_infos_from_slice(screens: &[Screen]) -> Vec<ScreenInfo> {
        screens
            .iter()
            .map(|s| ScreenInfo {
                id: s.id,
                name: s.name.clone(),
                width: s.bounds.width,
                height: s.bounds.height,
            })
            .collect()
    }

    fn pick_wallpaper_file() -> Option<String> {
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("powershell");
        cmd.args([
                "-NoProfile",
                "-STA",
                "-Command",
                "[void][System.Reflection.Assembly]::LoadWithPartialName('System.windows.forms'); $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = 'Images|*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp|Tous les fichiers|*.*'; $d.Title = 'Choisir un fond d''ecran'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Out.Write($d.FileName) }",
            ]);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let output = cmd.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() { None } else { Some(path) }
    }

    fn build_display(
        profile: &Profile,
        snapshot: &Snapshot,
        desktop_id: Id,
        screen_id: Id,
        prefs_by_surface: &BTreeMap<(Id, Id), ElementPrefs>,
        wallpaper_by_surface: &BTreeMap<(Id, Id), String>,
        custom_panel: Option<CustomPanelState>,
        header_panel: Option<HeaderPanel>,
        system_wallpaper_path: Option<&str>,
        has_pending_changes: bool,
        preview_scene: PreviewRenderScene,
    ) -> PanelDisplay {
        let prefs = prefs_by_surface
            .get(&(desktop_id, screen_id))
            .cloned()
            .unwrap_or_default();
        let screen_prefs = profile
            .screens
            .iter()
            .map(|screen| {
                (
                    screen.id,
                    prefs_by_surface
                        .get(&(desktop_id, screen.id))
                        .cloned()
                        .unwrap_or_default(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let screen_wallpapers = profile
            .screens
            .iter()
            .map(|screen| {
                let path = wallpaper_by_surface
                    .get(&(desktop_id, screen.id))
                    .cloned()
                    .or_else(|| {
                        wallpaper_path_for_surface(
                            profile,
                            desktop_id,
                            screen.id,
                            system_wallpaper_path,
                        )
                    });
                (screen.id, path)
            })
            .collect::<BTreeMap<_, _>>();
        let desktop_name = profile
            .desktops
            .iter()
            .find(|desktop| desktop.id == desktop_id)
            .map(|desktop| desktop.name.clone())
            .unwrap_or_else(|| "Bureau".into());
        let vd_status = format!(
            "Aperçu : {} · {} bureau(x) virtuel(s) détecté(s)",
            desktop_name,
            snapshot.virtual_desktops.desktops.len()
        );
        let pinned_note = format!("{} écran(s) actif(s)", profile.screens.len());
        let wallpaper_path = wallpaper_by_surface
            .get(&(desktop_id, screen_id))
            .cloned()
            .or_else(|| {
                wallpaper_path_for_surface(profile, desktop_id, screen_id, system_wallpaper_path)
            });
        let desktop_wallpapers = profile
            .desktops
            .iter()
            .map(|desktop| {
                let path = wallpaper_by_surface
                    .get(&(desktop.id, screen_id))
                    .cloned()
                    .or_else(|| {
                        wallpaper_path_for_surface(
                            profile,
                            desktop.id,
                            screen_id,
                            system_wallpaper_path,
                        )
                    });
                (desktop.id, path)
            })
            .collect();
        PanelDisplay {
            desktop_id,
            desktop_name,
            desktop_options: profile
                .desktops
                .iter()
                .map(|desktop| (desktop.id, desktop.name.clone()))
                .collect(),
            desktop_wallpapers,
            screen_id,
            screens: screen_infos_from_slice(&profile.screens),
            prefs: prefs.clone(),
            screen_prefs,
            screen_wallpapers,
            wallpaper_path,
            custom_panel,
            header_panel,
            virtual_desktop_status: vd_status,
            pinned_note,
            has_pending_changes,
            preview_scene,
        }
    }

    fn preferences_for_surface(profile: &Profile, desktop_id: Id, screen_id: Id) -> ElementPrefs {
        let mut prefs = ElementPrefs::default();
        for element in profile.elements_for_surface(desktop_id, screen_id) {
            match &element.kind {
                ElementKind::Taskbar { style } => {
                    prefs.taskbar_enabled = element.enabled;
                    prefs.taskbar_style = style.clone();
                    if let Some(v) = element
                        .properties
                        .get("taskbar_length_pct")
                        .and_then(|v| v.parse::<u32>().ok())
                    {
                        prefs.taskbar_length_pct = v.clamp(35, 100);
                    }
                    if let Some(v) = element
                        .properties
                        .get("taskbar_height_px")
                        .and_then(|v| v.parse::<u32>().ok())
                    {
                        prefs.taskbar_height_px = v.clamp(28, 64);
                    }
                    if let Some(v) = element
                        .properties
                        .get("taskbar_icon_size")
                        .and_then(|v| v.parse::<u32>().ok())
                    {
                        prefs.taskbar_icon_size = v.clamp(14, 34);
                    }
                }
                ElementKind::StartPanel => {
                    prefs.start_enabled = element.enabled;
                    prefs.start_compact = element
                        .properties
                        .get("start_compact")
                        .map(|v| v == "true")
                        .unwrap_or(prefs.start_compact);
                }
                ElementKind::Pills => {
                    prefs.pills_enabled = element.enabled;
                }
                ElementKind::NotificationArea => {
                    prefs.tray_enabled = element.enabled;
                }
                _ => {}
            }
        }
        prefs
    }

    fn wallpaper_path_for_surface(
        profile: &Profile,
        desktop_id: Id,
        screen_id: Id,
        fallback_path: Option<&str>,
    ) -> Option<String> {
        profile
            .elements_for_surface(desktop_id, screen_id)
            .into_iter()
            .find(|element| element.enabled && matches!(&element.kind, ElementKind::Wallpaper))
            .and_then(|element| {
                element
                    .properties
                    .get("wallpaper_path")
                    .or_else(|| element.properties.get("path"))
                    .filter(|path| !path.trim().is_empty())
                    .cloned()
            })
            .or_else(|| fallback_path.map(str::to_owned))
    }

    fn desktop_card_at(layout: &PanelLayout, desktop_ids: &[Id], x: i32, y: i32) -> Option<Id> {
        let count = desktop_ids.len();
        desktop_ids
            .iter()
            .enumerate()
            .find(|(index, _)| layout.desktop_card(*index, count).contains(x, y))
            .map(|(_, desktop_id)| *desktop_id)
    }

    fn read_system_wallpaper_path() -> Option<String> {
        let mut buffer = [0u16; 260];
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buffer.len() as u32,
                Some(buffer.as_mut_ptr().cast()),
                Default::default(),
            )
        };
        if ok.is_err() {
            return None;
        }
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        let path = String::from_utf16_lossy(&buffer[..len]);
        if path.trim().is_empty() {
            None
        } else {
            Some(path)
        }
    }

    unsafe fn make_font(height: i32, weight: i32) -> HFONT {
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                windows::Win32::Graphics::Gdi::FONT_CHARSET(0),
                windows::Win32::Graphics::Gdi::FONT_OUTPUT_PRECISION(0),
                windows::Win32::Graphics::Gdi::FONT_CLIP_PRECISION(0),
                windows::Win32::Graphics::Gdi::FONT_QUALITY(5), // CLEARTYPE_QUALITY
                0,
                PCWSTR(face.as_ptr()),
            )
        }
    }

    unsafe extern "system" fn settings_wnd_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_CLOSE => {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
                let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if !state.is_null() {
                    let mut client = RECT::default();
                    unsafe {
                        let _ = GetClientRect(hwnd, &mut client);
                        paint_panel(hdc, &mut *state, client);
                    }
                }
                unsafe {
                    let _ = EndPaint(hwnd, &paint);
                }
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if !state.is_null() {
                    let point = lparam_to_client_point(hwnd, lparam);
                    unsafe {
                        (*state).right_click = Some((point.x, point.y));
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if !state.is_null() {
                    let point = lparam_to_client_point(hwnd, lparam);
                    unsafe {
                        (*state).click = Some((point.x, point.y));
                    }
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if !state.is_null() {
                    unsafe {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                        drop(Box::from_raw(state));
                    }
                }
                unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    fn lparam_to_client_point(_hwnd: HWND, lparam: LPARAM) -> POINT {
        let packed = lparam.0 as u32;
        let point = POINT {
            x: i16::from_ne_bytes((packed as u16).to_ne_bytes()) as i32,
            y: i16::from_ne_bytes(((packed >> 16) as u16).to_ne_bytes()) as i32,
        };
        point
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe extern "system" fn preview_wnd_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &mut paint);
                let child = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PreviewElementState;
                if !child.is_null() {
                    if let Some(canvas) = (*child).canvas.as_mut() {
                        let _ = canvas.render(&(*child).scene);
                    }
                }
                let _ = EndPaint(hwnd, &paint);
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                let parent = GetParent(hwnd).unwrap_or_default();
                let state = GetWindowLongPtrW(parent, GWLP_USERDATA) as *mut WindowState;
                let child = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PreviewElementState;
                if !state.is_null() && !child.is_null() {
                    let local = lparam_to_client_point(hwnd, lparam);
                    let point = POINT {
                        x: local.x + (*child).origin_x,
                        y: local.y + (*child).origin_y,
                    };
                    if message == WM_LBUTTONDOWN {
                        (*state).click = Some((point.x, point.y));
                    } else {
                        (*state).right_click = Some((point.x, point.y));
                    }
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let child = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PreviewElementState;
                if !child.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(child));
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }

    unsafe fn paint_panel(hdc: HDC, state: &mut WindowState, client: RECT) {
        let display = &state.display;
        let width = (client.right - client.left).max(1) as u32;
        let height = (client.bottom - client.top).max(1) as u32;
        let reserve = display
            .custom_panel
            .as_ref()
            .map(|p| custom_panel_height(p) + 28)
            .unwrap_or(0);
        let layout = PanelLayout::new_with_bottom_reserve(width, height, reserve);

        unsafe {
            let _ = SetBkMode(hdc, TRANSPARENT);
            let old_font = SelectObject(hdc, HGDIOBJ(state.font_ui.0));

            // Fond général sombre
            fill(
                hdc,
                Rect {
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                BG_CANVAS,
            );

            // Header compact
            fill(hdc, layout.header, BG_HEADER);
            fill(
                hdc,
                Rect {
                    x: 0,
                    y: layout.header.height as i32 - 1,
                    width,
                    height: 1,
                },
                BORDER_SUBTLE,
            );

            // Emplacement logo (à gauche)
            if let Some(bmp) = state.logo_bitmap {
                paint_cached_bitmap(hdc, layout.logo_slot, bmp, state.logo_size);
            } else {
                rounded_fill_border(hdc, layout.logo_slot, BG_CARD_ACTIVE, ACCENT, 8);
                let _ = SelectObject(hdc, HGDIOBJ(state.font_title.0));
                draw_text(
                    hdc,
                    layout.logo_slot.x + 8,
                    layout.logo_slot.y + 4,
                    "M",
                    ACCENT,
                );
            }
            let _ = SelectObject(hdc, HGDIOBJ(state.font_title.0));
            draw_text(
                hdc,
                layout.logo_slot.x + 44,
                15,
                "MultiShell-One",
                TEXT_PRIMARY,
            );

            // Boutons Header (à droite)
            let _ = SelectObject(hdc, HGDIOBJ(state.font_ui.0));
            let draw_header_btn = |rect: Rect, label: &str, active: bool| {
                rounded_fill_border(
                    hdc,
                    rect,
                    if active { BG_CARD_ACTIVE } else { BG_PILL },
                    if active { ACCENT } else { BORDER_SUBTLE },
                    8,
                );
                draw_text(
                    hdc,
                    rect.x + 18,
                    rect.y + 7,
                    label,
                    if active { ACCENT } else { TEXT_PRIMARY },
                );
            };
            if display.has_pending_changes {
                rounded_fill_border(hdc, layout.btn_apply, ACCENT, ACCENT, 8);
                draw_text(
                    hdc,
                    layout.btn_apply.x + 18,
                    layout.btn_apply.y + 7,
                    "Appliquer",
                    Rgba(255, 255, 255, 255),
                );
            }
            draw_header_btn(
                layout.btn_settings,
                "Réglages",
                display.header_panel == Some(HeaderPanel::Settings),
            );
            draw_header_btn(
                layout.btn_status,
                "Statut",
                display.header_panel == Some(HeaderPanel::Status),
            );

            // Bandeau horizontal des bureaux virtuels (cards alignées)
            let count = display.desktop_options.len();
            for (index, (desktop_id, label)) in display.desktop_options.iter().enumerate() {
                let card = layout.desktop_card(index, count);
                let selected = *desktop_id == display.desktop_id;
                rounded_fill_border(
                    hdc,
                    card,
                    if selected { BG_CARD_ACTIVE } else { BG_CARD },
                    if selected { ACCENT } else { BORDER_SUBTLE },
                    10,
                );
                let thumb = Rect {
                    x: card.x + 10,
                    y: card.y + 10,
                    width: 56,
                    height: 36,
                };
                let thumb_path = display
                    .desktop_wallpapers
                    .iter()
                    .find(|(id, _)| *id == *desktop_id)
                    .and_then(|(_, p)| p.clone());
                let mut painted = false;
                if let Some(path) = thumb_path.as_deref() {
                    if let Some(entry) = state.wallpaper_cache.get(path) {
                        paint_cached_bitmap(hdc, thumb, entry.bitmap, entry.size);
                        painted = true;
                    }
                }
                if !painted {
                    if let Some(path) = state.wallpaper_path.clone() {
                        if let Some(entry) = state.wallpaper_cache.get(&path) {
                            paint_cached_bitmap(hdc, thumb, entry.bitmap, entry.size);
                            painted = true;
                        }
                    }
                }
                if !painted {
                    rounded_fill(hdc, thumb, Rgba(30, 58, 138, 255), 5);
                }
                frame(hdc, thumb, if selected { ACCENT } else { BORDER_SUBTLE });

                let _ = SelectObject(hdc, HGDIOBJ(state.font_ui.0));
                draw_text(
                    hdc,
                    card.x + 76,
                    card.y + 11,
                    &truncate_label(label, 14),
                    if selected { TEXT_PRIMARY } else { TEXT_MUTED },
                );
                let _ = SelectObject(hdc, HGDIOBJ(state.font_small.0));
                draw_text(
                    hdc,
                    card.x + 76,
                    card.y + 31,
                    if selected { "Aperçu" } else { "Bureau" },
                    if selected { ACCENT } else { TEXT_MUTED },
                );
            }

            // Zone d'aperçu multi-écrans côte à côte
            let monitors = compute_side_by_side_monitors(
                layout.preview_area,
                &display.screens,
                &display.screen_prefs,
                &display.prefs,
            );
            for (screen_id, rects) in &monitors {
                let screen = display.screens.iter().find(|s| s.id == *screen_id);
                let selected = *screen_id == display.screen_id;
                let mon = rects.monitor;

                // Badge label au-dessus du moniteur
                let _ = SelectObject(hdc, HGDIOBJ(state.font_small.0));
                let badge_text = match screen {
                    Some(s) => format!(
                        "{} · {} · {}×{}",
                        truncate_label(&display.desktop_name, 14),
                        s.name,
                        s.width,
                        s.height
                    ),
                    None => "Écran".into(),
                };
                draw_text(
                    hdc,
                    mon.x + 2,
                    mon.y - 20,
                    &badge_text,
                    if selected { ACCENT } else { TEXT_MUTED },
                );

                // Fond d'écran réel (cache) par écran/bureau
                let wp_path = display.screen_wallpapers.get(screen_id).cloned().flatten();
                let mut painted = false;
                if let Some(path) = wp_path {
                    if let Some(entry) = state.wallpaper_cache.get(&path) {
                        paint_cached_bitmap(hdc, mon, entry.bitmap, entry.size);
                        painted = true;
                    }
                }
                if !painted {
                    if let Some(path) = state.wallpaper_path.clone() {
                        if let Some(entry) = state.wallpaper_cache.get(&path) {
                            paint_cached_bitmap(hdc, mon, entry.bitmap, entry.size);
                            painted = true;
                        }
                    }
                }
                if !painted {
                    fill(hdc, mon, Rgba(24, 34, 52, 255));
                }

                // Contour du moniteur
                frame(hdc, mon, if selected { ACCENT } else { BORDER_SUBTLE });
                if selected {
                    frame(
                        hdc,
                        Rect {
                            x: mon.x - 1,
                            y: mon.y - 1,
                            width: mon.width + 2,
                            height: mon.height + 2,
                        },
                        ACCENT,
                    );
                }

            }

            // Petit panneau flottant header (à définir)
            if let Some(panel) = display.header_panel {
                let panel_rect = Rect {
                    x: width as i32 - 300,
                    y: 62,
                    width: 282,
                    height: 112,
                };
                rounded_fill_border(hdc, panel_rect, BG_HEADER, ACCENT, 10);
                let _ = SelectObject(hdc, HGDIOBJ(state.font_ui.0));
                let title = match panel {
                    HeaderPanel::Settings => "Réglages généraux",
                    HeaderPanel::Status => "Statut du système",
                };
                draw_text(hdc, panel_rect.x + 14, panel_rect.y + 14, title, ACCENT);
                let _ = SelectObject(hdc, HGDIOBJ(state.font_small.0));
                let (line1, line2) = match panel {
                    HeaderPanel::Settings => (
                        "Contenu à définir.",
                        "Clic droit sur un élément de l'aperçu.",
                    ),
                    HeaderPanel::Status => (
                        display.virtual_desktop_status.as_str(),
                        display.pinned_note.as_str(),
                    ),
                };
                draw_text(
                    hdc,
                    panel_rect.x + 14,
                    panel_rect.y + 46,
                    line1,
                    TEXT_PRIMARY,
                );
                draw_text(hdc, panel_rect.x + 14, panel_rect.y + 70, line2, TEXT_MUTED);
            }

            // Panneau de personnalisation (sous l'aperçu)
            if let Some(panel) = display.custom_panel.as_ref() {
                let _ = SelectObject(hdc, HGDIOBJ(state.font_small.0));
                paint_custom_panel(hdc, panel, &display.prefs, display, width, height);
            }

            let _ = SelectObject(hdc, old_font);
        }
    }

    #[allow(dead_code)]
    unsafe fn paint_monitor_zones(
        hdc: HDC,
        state: &WindowState,
        rects: &MonitorPreviewRects,
        prefs: &ElementPrefs,
    ) {
        unsafe {
            let disabled_fill = Rgba(20, 24, 32, 120);
            let disabled_border = Rgba(60, 66, 78, 160);
            let disabled_text = Rgba(130, 136, 150, 180);

            // Start pill
            let start_fill = if prefs.start_enabled {
                Rgba(18, 22, 30, 240)
            } else {
                disabled_fill
            };
            let start_border = if prefs.start_enabled {
                Rgba(71, 85, 105, 255)
            } else {
                disabled_border
            };
            rounded_fill_border(hdc, rects.start, start_fill, start_border, 8);
            let cx = rects.start.x
                + if prefs.start_compact {
                    rects.start.width as i32 / 2
                } else {
                    16
                };
            let cy = rects.start.y + rects.start.height as i32 / 2;
            let tile = (rects.start.height as i32 / 7).clamp(3, 5);
            let win_blue = if prefs.start_enabled {
                Rgba(0, 164, 239, 255)
            } else {
                Rgba(90, 110, 130, 160)
            };
            for (dx, dy) in [
                (-tile - 1, -tile - 1),
                (1, -tile - 1),
                (-tile - 1, 1),
                (1, 1),
            ] {
                fill(
                    hdc,
                    Rect {
                        x: cx + dx,
                        y: cy + dy,
                        width: tile as u32,
                        height: tile as u32,
                    },
                    win_blue,
                );
            }
            if !prefs.start_compact {
                let _ = SelectObject(hdc, HGDIOBJ(state.font_small.0));
                draw_text(
                    hdc,
                    rects.start.x + 28,
                    rects.start.y + (rects.start.height as i32 - 14) / 2,
                    if prefs.start_enabled {
                        "Start"
                    } else {
                        "Start (off)"
                    },
                    if prefs.start_enabled {
                        TEXT_PRIMARY
                    } else {
                        disabled_text
                    },
                );
            }

            // Taskbar dock
            let tb_radius = match prefs.taskbar_style {
                TaskbarStyle::FullWidth | TaskbarStyle::Classic => 0,
                TaskbarStyle::Dock => 8,
                TaskbarStyle::Pill | TaskbarStyle::NotchedPill => (rects.taskbar.height / 2) as i32,
            };
            rounded_fill_border(
                hdc,
                rects.taskbar,
                if prefs.taskbar_enabled {
                    Rgba(18, 22, 30, 240)
                } else {
                    disabled_fill
                },
                if prefs.taskbar_enabled {
                    Rgba(71, 85, 105, 255)
                } else {
                    disabled_border
                },
                tb_radius,
            );
            let cfg_w = 42u32.min(rects.taskbar.width / 3);
            let cfg_rect = Rect {
                x: rects.taskbar.x + 5,
                y: rects.taskbar.y + 5,
                width: cfg_w,
                height: rects.taskbar.height.saturating_sub(10).max(12),
            };
            rounded_fill(
                hdc,
                cfg_rect,
                if prefs.taskbar_enabled {
                    Rgba(51, 80, 106, 255)
                } else {
                    Rgba(45, 50, 60, 160)
                },
                5,
            );
            let _ = SelectObject(hdc, HGDIOBJ(state.font_small.0));
            draw_text(
                hdc,
                cfg_rect.x + 4,
                cfg_rect.y + (cfg_rect.height as i32 - 13) / 2,
                "Cfg",
                if prefs.taskbar_enabled {
                    TEXT_PRIMARY
                } else {
                    disabled_text
                },
            );
            let icon_sz = prefs
                .taskbar_icon_size
                .min(rects.taskbar.height.saturating_sub(10))
                .max(10);
            let mut ix = cfg_rect.x + cfg_rect.width as i32 + 7;
            let colors = [
                Rgba(250, 204, 21, 255),
                Rgba(59, 130, 246, 255),
                Rgba(56, 189, 248, 255),
                Rgba(168, 85, 247, 255),
            ];
            for (idx, col) in colors.iter().enumerate() {
                if ix + icon_sz as i32 > rects.taskbar.x + rects.taskbar.width as i32 - 6 {
                    break;
                }
                let ir = Rect {
                    x: ix,
                    y: rects.taskbar.y + (rects.taskbar.height as i32 - icon_sz as i32) / 2,
                    width: icon_sz,
                    height: icon_sz,
                };
                let c = if prefs.taskbar_enabled {
                    *col
                } else {
                    Rgba(90, 96, 110, 140)
                };
                rounded_fill(hdc, ir, c, 4);
                if idx == 0 {
                    fill(
                        hdc,
                        Rect {
                            x: ir.x + 3,
                            y: rects.taskbar.y + rects.taskbar.height as i32 - 3,
                            width: icon_sz.saturating_sub(6),
                            height: 2,
                        },
                        if prefs.taskbar_enabled {
                            ACCENT
                        } else {
                            disabled_border
                        },
                    );
                }
                ix += icon_sz as i32 + 6;
            }
            if !prefs.taskbar_enabled {
                draw_text(
                    hdc,
                    rects.taskbar.x + rects.taskbar.width as i32 / 2 - 10,
                    rects.taskbar.y + (rects.taskbar.height as i32 - 13) / 2,
                    "off",
                    disabled_text,
                );
            }

            // Pills
            rounded_fill_border(
                hdc,
                rects.pills,
                if prefs.pills_enabled {
                    Rgba(48, 42, 62, 240)
                } else {
                    disabled_fill
                },
                if prefs.pills_enabled {
                    Rgba(100, 90, 128, 255)
                } else {
                    disabled_border
                },
                8,
            );
            let mut pill_items = Vec::new();
            if prefs.pill_weather {
                pill_items.push("18°");
            }
            if prefs.pill_media {
                pill_items.push("♪");
            }
            if prefs.pill_stats {
                pill_items.push("CPU");
            }
            if prefs.pill_network {
                pill_items.push("WiFi");
            }
            let pill_label = if !prefs.pills_enabled {
                "Pills (off)".to_string()
            } else if pill_items.is_empty() {
                "Pills".to_string()
            } else {
                pill_items.join(" · ")
            };
            draw_text(
                hdc,
                rects.pills.x + 7,
                rects.pills.y + (rects.pills.height as i32 - 13) / 2,
                &truncate_label(&pill_label, 14),
                if prefs.pills_enabled {
                    TEXT_PRIMARY
                } else {
                    disabled_text
                },
            );

            // Tray
            rounded_fill_border(
                hdc,
                rects.tray,
                if prefs.tray_enabled {
                    Rgba(34, 52, 44, 240)
                } else {
                    disabled_fill
                },
                if prefs.tray_enabled {
                    Rgba(74, 110, 94, 255)
                } else {
                    disabled_border
                },
                8,
            );
            let mut tray_parts = Vec::new();
            if prefs.tray_hidden_zone {
                tray_parts.push("^");
            }
            if prefs.tray_show_time {
                tray_parts.push(if prefs.tray_24h { "14:55" } else { "2:55P" });
            }
            if prefs.tray_show_date {
                tray_parts.push("29/12");
            }
            let tray_label = if !prefs.tray_enabled {
                "Tray (off)".to_string()
            } else if tray_parts.is_empty() {
                "Tray".to_string()
            } else {
                tray_parts.join(" ")
            };
            draw_text(
                hdc,
                rects.tray.x + 7,
                rects.tray.y + (rects.tray.height as i32 - 13) / 2,
                &truncate_label(&tray_label, 14),
                if prefs.tray_enabled {
                    TEXT_PRIMARY
                } else {
                    disabled_text
                },
            );
        }
    }

    fn custom_panel_height(panel: &CustomPanelState) -> u32 {
        match panel.target {
            CustomTarget::Start => 124,
            CustomTarget::Wallpaper => 148,
            _ => 196,
        }
    }

    fn custom_panel_rect(client_width: u32, client_height: u32, panel: &CustomPanelState) -> Rect {
        let h = custom_panel_height(panel);
        Rect {
            x: 22,
            y: client_height as i32 - h as i32 - 18,
            width: client_width.saturating_sub(44),
            height: h,
        }
    }

    unsafe fn paint_custom_panel(
        hdc: HDC,
        panel: &CustomPanelState,
        prefs: &ElementPrefs,
        display: &PanelDisplay,
        client_w: u32,
        client_h: u32,
    ) {
        let rect = custom_panel_rect(client_w, client_h, panel);
        unsafe {
            rounded_fill_border(hdc, rect, BG_HEADER, ACCENT, 10);
            let title = match panel.target {
                CustomTarget::Taskbar => "PERSONNALISER · TASKBAR",
                CustomTarget::Tray => "PERSONNALISER · TRAY",
                CustomTarget::Pills => "PERSONNALISER · PILLS",
                CustomTarget::Start => "PERSONNALISER · START",
                CustomTarget::Wallpaper => "PERSONNALISER · FOND D'ÉCRAN",
            };
            draw_text(hdc, rect.x + 12, rect.y + 10, title, ACCENT);

            let screen_name = display
                .screens
                .iter()
                .find(|s| s.id == panel.screen_id)
                .map(|s| s.name.as_str())
                .unwrap_or("écran");
            let desktop_name = display
                .desktop_options
                .iter()
                .find(|(id, _)| *id == panel.desktop_id)
                .map(|(_, n)| n.as_str())
                .unwrap_or("bureau");
            let subtitle = format!("Cible: {} / {}", desktop_name, screen_name);
            draw_text(
                hdc,
                rect.x + 260,
                rect.y + 10,
                &truncate_label(&subtitle, 60),
                TEXT_MUTED,
            );

            let on_off = |enabled: bool| if enabled { "ON" } else { "OFF" };
            let rows: Vec<String> = match panel.target {
                CustomTarget::Taskbar => vec![
                    format!(
                        "Taskbar custom (ce bureau) : {}",
                        on_off(prefs.taskbar_enabled)
                    ),
                    format!("Forme : {}", taskbar_style_name(&prefs.taskbar_style)),
                    format!("Longueur : {}%   [- / +]", prefs.taskbar_length_pct),
                    format!("Hauteur : {}px    [- / +]", prefs.taskbar_height_px),
                    format!("Taille icônes : {}px [- / +]", prefs.taskbar_icon_size),
                    "Fermer".into(),
                ],
                CustomTarget::Tray => vec![
                    format!("Tray custom (ce bureau) : {}", on_off(prefs.tray_enabled)),
                    format!("Afficher date : {}", on_off(prefs.tray_show_date)),
                    format!("Afficher heure : {}", on_off(prefs.tray_show_time)),
                    format!("Format : {}", if prefs.tray_24h { "24h" } else { "12h" }),
                    format!("Icônes cachées : {}", on_off(prefs.tray_hidden_zone)),
                    "Fermer".into(),
                ],
                CustomTarget::Pills => vec![
                    format!("Pills custom (ce bureau) : {}", on_off(prefs.pills_enabled)),
                    format!("Widget Météo : {}", on_off(prefs.pill_weather)),
                    format!("Widget Média : {}", on_off(prefs.pill_media)),
                    format!("Widget CPU/RAM : {}", on_off(prefs.pill_stats)),
                    format!("Widget Réseau : {}", on_off(prefs.pill_network)),
                    "Fermer".into(),
                ],
                CustomTarget::Start => vec![
                    format!("Start custom (ce bureau) : {}", on_off(prefs.start_enabled)),
                    format!(
                        "Mode : {}",
                        if prefs.start_compact {
                            "Icône Win11"
                        } else {
                            "Complet"
                        }
                    ),
                    "Fermer".into(),
                ],
                CustomTarget::Wallpaper => {
                    let current = display
                        .wallpaper_path
                        .clone()
                        .unwrap_or_else(|| "(aucun)".into());
                    vec![
                        "Changer le fond d'écran... (explorateur)".into(),
                        format!("Actuel: {}", truncate_label(&current, 72)),
                        "Fermer".into(),
                    ]
                }
            };

            for (index, text) in rows.iter().enumerate() {
                let row_rect = Rect {
                    x: rect.x + 8,
                    y: rect.y + 34 + index as i32 * 28,
                    width: rect.width.saturating_sub(16),
                    height: 24,
                };
                rounded_fill(hdc, row_rect, BG_PILL, 5);
                draw_text(hdc, row_rect.x + 8, row_rect.y + 5, text, TEXT_PRIMARY);
            }
        }
    }

    fn taskbar_style_name(style: &TaskbarStyle) -> &'static str {
        match style {
            TaskbarStyle::FullWidth => "FullWidth",
            TaskbarStyle::Dock => "Dock",
            TaskbarStyle::Pill => "Pill",
            TaskbarStyle::NotchedPill => "NotchedPill",
            TaskbarStyle::Classic => "Classic",
        }
    }

    fn truncate_label(value: &str, max_chars: usize) -> String {
        let mut chars = value.chars();
        let truncated: String = chars.by_ref().take(max_chars).collect();
        if chars.next().is_some() {
            format!("{truncated}…")
        } else {
            truncated
        }
    }

    unsafe fn draw_text(hdc: HDC, x: i32, y: i32, text: &str, color: Rgba) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let previous = SetTextColor(hdc, to_colorref(color));
            let _ = TextOutW(hdc, x, y, &wide);
            let _ = SetTextColor(hdc, previous);
        }
    }

    unsafe fn fill(hdc: HDC, rect: Rect, color: Rgba) {
        let native = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width as i32,
            bottom: rect.y + rect.height as i32,
        };
        let brush = unsafe { CreateSolidBrush(to_colorref(color)) };
        unsafe {
            let _ = FillRect(hdc, &native, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    unsafe fn rounded_fill(hdc: HDC, rect: Rect, color: Rgba, radius: i32) {
        unsafe { rounded_fill_border(hdc, rect, color, color, radius) };
    }

    unsafe fn rounded_fill_border(
        hdc: HDC,
        rect: Rect,
        fill_color: Rgba,
        border_color: Rgba,
        radius: i32,
    ) {
        if radius == 0 {
            unsafe {
                fill(hdc, rect, fill_color);
                if border_color != fill_color {
                    frame(hdc, rect, border_color);
                }
            }
            return;
        }
        let brush = unsafe { CreateSolidBrush(to_colorref(fill_color)) };
        let pen = unsafe { CreatePen(PS_SOLID, 1, to_colorref(border_color)) };
        let right = rect.x + rect.width as i32;
        let bottom = rect.y + rect.height as i32;
        let previous_brush = unsafe { SelectObject(hdc, HGDIOBJ(brush.0)) };
        let previous_pen = unsafe { SelectObject(hdc, HGDIOBJ(pen.0)) };
        unsafe {
            let _ = RoundRect(hdc, rect.x, rect.y, right, bottom, radius * 2, radius * 2);
            let _ = SelectObject(hdc, previous_pen);
            let _ = SelectObject(hdc, previous_brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
            let _ = DeleteObject(HGDIOBJ(pen.0));
        }
    }

    unsafe fn frame(hdc: HDC, rect: Rect, color: Rgba) {
        let native = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width as i32,
            bottom: rect.y + rect.height as i32,
        };
        let brush = unsafe { CreateSolidBrush(to_colorref(color)) };
        unsafe {
            let _ = FrameRect(hdc, &native, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    unsafe fn paint_cached_bitmap(hdc: HDC, rect: Rect, bitmap: HBITMAP, size: (i32, i32)) {
        if size.0 <= 0 || size.1 <= 0 {
            return;
        }
        let source = unsafe { CreateCompatibleDC(Some(hdc)) };
        if source.is_invalid() {
            return;
        }
        let previous = unsafe { SelectObject(source, HGDIOBJ(bitmap.0)) };
        unsafe {
            let _ = SetStretchBltMode(hdc, HALFTONE);
            let _ = StretchBlt(
                hdc,
                rect.x,
                rect.y,
                rect.width as i32,
                rect.height as i32,
                Some(source),
                0,
                0,
                size.0,
                size.1,
                SRCCOPY,
            );
            let _ = SelectObject(source, previous);
            let _ = DeleteDC(source);
        }
    }

    const WALLPAPER_CACHE_MAX: usize = 8;
    const WALLPAPER_DECODE_MAX_PX: u32 = 1920;

    unsafe fn ensure_wallpaper_cached(
        cache: &mut BTreeMap<String, CachedBitmap>,
        cache_tick: &mut u64,
        path: &str,
    ) {
        if path.trim().is_empty() {
            return;
        }
        *cache_tick += 1;
        if let Some(entry) = cache.get_mut(path) {
            entry.last_use = *cache_tick;
            return;
        }
        if let Some((bitmap, w, h)) = unsafe { load_wic_bitmap(path, WALLPAPER_DECODE_MAX_PX) } {
            cache.insert(
                path.to_string(),
                CachedBitmap {
                    bitmap,
                    size: (w, h),
                    last_use: *cache_tick,
                },
            );
        }
    }

    unsafe fn prune_wallpaper_cache(
        cache: &mut BTreeMap<String, CachedBitmap>,
        needed: &std::collections::BTreeSet<String>,
    ) {
        let stale: Vec<String> = cache
            .keys()
            .filter(|k| !needed.contains(*k))
            .cloned()
            .collect();
        for key in stale {
            if let Some(entry) = cache.remove(&key) {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(entry.bitmap.0));
                }
            }
        }
        while cache.len() > WALLPAPER_CACHE_MAX {
            let Some((oldest_key, _)) = cache
                .iter()
                .min_by_key(|(_, v)| v.last_use)
                .map(|(k, v)| (k.clone(), v.last_use))
            else {
                break;
            };
            if let Some(entry) = cache.remove(&oldest_key) {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(entry.bitmap.0));
                }
            }
        }
    }

    unsafe fn load_wic_bitmap(path: &str, max_px: u32) -> Option<(HBITMAP, i32, i32)> {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let factory: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()? };
        let mut wide: Vec<u16> = path.encode_utf16().collect();
        wide.push(0);
        let decoder = unsafe {
            factory
                .CreateDecoderFromFilename(
                    PCWSTR(wide.as_ptr()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnLoad,
                )
                .ok()?
        };
        let frame = unsafe { decoder.GetFrame(0).ok()? };
        let mut width = 0u32;
        let mut height = 0u32;
        unsafe {
            frame.GetSize(&mut width, &mut height).ok()?;
        }
        if width == 0 || height == 0 {
            return None;
        }

        // Scale down to target size to cap memory (biggest win).
        let max_dim = width.max(height);
        let (target_w, target_h) = if max_dim > max_px {
            let scale = max_px as f32 / max_dim as f32;
            (
                ((width as f32 * scale).round() as u32).max(1),
                ((height as f32 * scale).round() as u32).max(1),
            )
        } else {
            (width, height)
        };

        let source: IWICBitmapSource = if target_w != width || target_h != height {
            let scaler = unsafe { factory.CreateBitmapScaler().ok()? };
            unsafe {
                scaler
                    .Initialize(&frame, target_w, target_h, WICBitmapInterpolationModeFant)
                    .ok()?;
            }
            windows::core::Interface::cast::<IWICBitmapSource>(&scaler).ok()?
        } else {
            windows::core::Interface::cast::<IWICBitmapSource>(&frame).ok()?
        };

        let converter = unsafe { factory.CreateFormatConverter().ok()? };
        unsafe {
            converter
                .Initialize(
                    &source,
                    &GUID_WICPixelFormat32bppBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
        }
        let mut out_w = 0u32;
        let mut out_h = 0u32;
        unsafe {
            converter.GetSize(&mut out_w, &mut out_h).ok()?;
        }
        if out_w == 0 || out_h == 0 {
            return None;
        }

        let stride = out_w.checked_mul(4)? as i32;
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: out_w as i32,
                biHeight: -(out_h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap =
            unsafe { CreateDIBSection(None, &mut info, DIB_RGB_COLORS, &mut bits, None, 0).ok()? };
        if bits.is_null() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            return None;
        }
        // Decode directly into the DIB pixels (no extra full-res Vec copy).
        let buffer = unsafe {
            std::slice::from_raw_parts_mut(
                bits.cast::<u8>(),
                (stride.unsigned_abs() * out_h) as usize,
            )
        };
        if unsafe { converter.CopyPixels(std::ptr::null(), stride.unsigned_abs(), buffer) }.is_err()
        {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            return None;
        }
        Some((bitmap, out_w as i32, out_h as i32))
    }

    fn to_colorref(color: Rgba) -> COLORREF {
        COLORREF(u32::from(color.0) | (u32::from(color.1) << 8) | (u32::from(color.2) << 16))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use ms_core::{Element, Screen, SurfaceConfig, VirtualDesktop};

        fn surface_element(
            id: u128,
            kind: ElementKind,
            properties: BTreeMap<String, String>,
        ) -> Element {
            Element {
                id: Id::from_u128(id),
                kind,
                bounds: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                enabled: true,
                properties,
            }
        }

        fn two_desktop_profile() -> (Profile, Id, Id, Id) {
            let first_desktop = Id::from_u128(10);
            let second_desktop = Id::from_u128(11);
            let screen_id = Id::from_u128(20);
            let screen = Screen {
                id: screen_id,
                device_path: String::new(),
                edid_fingerprint: None,
                name: "DISPLAY1".into(),
                bounds: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                work_area: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1040,
                },
                dpi: 96,
                primary: true,
            };
            let profile = Profile {
                id: Id::from_u128(1),
                name: "Test".into(),
                desktops: vec![
                    VirtualDesktop {
                        id: first_desktop,
                        name: "Travail".into(),
                        ordinal: 0,
                    },
                    VirtualDesktop {
                        id: second_desktop,
                        name: "Personnel".into(),
                        ordinal: 1,
                    },
                ],
                screens: vec![screen],
                elements: Vec::new(),
                surfaces: vec![
                    SurfaceConfig {
                        desktop_id: first_desktop,
                        screen_id,
                        elements: vec![
                            surface_element(
                                31,
                                ElementKind::Taskbar {
                                    style: TaskbarStyle::Dock,
                                },
                                BTreeMap::new(),
                            ),
                            surface_element(
                                32,
                                ElementKind::Wallpaper,
                                BTreeMap::from([("wallpaper_path".into(), "work.jpg".into())]),
                            ),
                        ],
                    },
                    SurfaceConfig {
                        desktop_id: second_desktop,
                        screen_id,
                        elements: vec![
                            surface_element(
                                33,
                                ElementKind::Taskbar {
                                    style: TaskbarStyle::Pill,
                                },
                                BTreeMap::new(),
                            ),
                            surface_element(
                                34,
                                ElementKind::Wallpaper,
                                BTreeMap::from([("wallpaper_path".into(), "personal.jpg".into())]),
                            ),
                        ],
                    },
                ],
            };
            (profile, first_desktop, second_desktop, screen_id)
        }

        #[test]
        fn desktop_card_hit_test_returns_the_clicked_desktop() {
            let layout = PanelLayout::new(1280, 760);
            let desktop_ids = [Id::from_u128(10), Id::from_u128(11)];
            let second_card = layout.desktop_card(1, desktop_ids.len());

            assert_eq!(
                desktop_card_at(&layout, &desktop_ids, second_card.x + 5, second_card.y + 5),
                Some(desktop_ids[1])
            );
            assert_eq!(
                desktop_card_at(
                    &layout,
                    &desktop_ids,
                    layout.header.x + 2,
                    layout.header.y + 2
                ),
                None
            );
        }

        #[test]
        fn selected_desktop_resolves_its_own_taskbar_and_wallpaper() {
            let (profile, first, second, screen_id) = two_desktop_profile();

            assert_eq!(
                preferences_for_surface(&profile, first, screen_id).taskbar_style,
                TaskbarStyle::Dock
            );
            assert_eq!(
                preferences_for_surface(&profile, second, screen_id).taskbar_style,
                TaskbarStyle::Pill
            );
            assert_eq!(
                wallpaper_path_for_surface(&profile, first, screen_id, Some("system.jpg")),
                Some("work.jpg".into())
            );
            assert_eq!(
                wallpaper_path_for_surface(&profile, second, screen_id, Some("system.jpg")),
                Some("personal.jpg".into())
            );
            assert_eq!(
                wallpaper_path_for_surface(&profile, first, Id::from_u128(99), Some("system.jpg")),
                Some("system.jpg".into())
            );
        }

        #[test]
        fn desktop_cards_clear_header_and_preview_labels_sit_below_cards() {
            let layout = PanelLayout::new(1280, 760);
            let cards: Vec<_> = (0..3).map(|index| layout.desktop_card(index, 3)).collect();
            let header_bottom = layout.header.y + layout.header.height as i32;
            let cards_bottom = cards[0].y + cards[0].height as i32;

            assert!(cards.iter().all(|card| card.y >= header_bottom));

            let screens = [
                ScreenInfo {
                    id: Id::from_u128(1),
                    name: "DISPLAY1".into(),
                    width: 1920,
                    height: 1080,
                },
                ScreenInfo {
                    id: Id::from_u128(2),
                    name: "DISPLAY2".into(),
                    width: 1920,
                    height: 1200,
                },
            ];
            let fallback = ElementPrefs::default();
            let monitors = compute_side_by_side_monitors(
                layout.preview_area,
                &screens,
                &BTreeMap::new(),
                &fallback,
            );

            assert!(monitors.iter().all(|(_, rects)| {
                let label_y = rects.monitor.y - 20;
                label_y >= cards_bottom && label_y - cards_bottom <= 16
            }));
        }
    }
}

#[cfg(windows)]
pub use windows_renderer::{SettingsPreviewController, SettingsPreviewWindow};

#[cfg(not(windows))]
pub struct SettingsPreviewWindow;
