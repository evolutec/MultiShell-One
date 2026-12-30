//! Contrats UI indépendants du toolkit : preview non destructif et navigation Settings.

use ms_core::{Element, ElementKind, Id, Profile, Rect, Screen, Snapshot, TaskbarStyle};
use ms_platform_windows::{
    TaskbarLayout, TaskbarVisualGeometry, plan_taskbar_layout, plan_taskbar_visual_geometry,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettingsSection {
    Overview,
    Profiles,
    VirtualDesktops,
    Screens,
    Customization,
    Wallpaper,
    Taskbar,
    Icons,
    NotificationArea,
    Start,
    Pills,
    AltTab,
    WindowLayouts,
    ControlCenter,
    Plugins,
    Application,
    Diagnostics,
}

impl SettingsSection {
    pub const ALL: [Self; 17] = [
        Self::Overview,
        Self::Profiles,
        Self::VirtualDesktops,
        Self::Screens,
        Self::Customization,
        Self::Taskbar,
        Self::Wallpaper,
        Self::Icons,
        Self::NotificationArea,
        Self::Start,
        Self::Pills,
        Self::AltTab,
        Self::WindowLayouts,
        Self::ControlCenter,
        Self::Plugins,
        Self::Application,
        Self::Diagnostics,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Vue d’ensemble",
            Self::Profiles => "Profils",
            Self::VirtualDesktops => "Bureaux virtuels",
            Self::Screens => "Écrans",
            Self::Customization => "Personnalisation",
            Self::Wallpaper => "Fond d’écran",
            Self::Taskbar => "Taskbar",
            Self::Icons => "Icônes du bureau",
            Self::NotificationArea => "Zone de notification",
            Self::Start => "Menu Start",
            Self::Pills => "Pills",
            Self::AltTab => "Alt+Tab",
            Self::WindowLayouts => "Layouts de fenêtres",
            Self::ControlCenter => "Control Center",
            Self::Plugins => "Plugins et applications",
            Self::Application => "Application",
            Self::Diagnostics => "Diagnostics",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Overview => "Résumé de la configuration et de son état.",
            Self::Profiles => "Choisissez le profil de personnalisation actif.",
            Self::VirtualDesktops => "Associez une configuration à chaque bureau virtuel.",
            Self::Screens => "Consultez la géométrie, le DPI et l’état des écrans.",
            Self::Customization => "Configurez le shell visuel sans modifier Windows.",
            Self::Wallpaper => "Fond d’écran par bureau et par écran.",
            Self::Taskbar => "Style et aperçu de la barre des tâches.",
            Self::Icons => "Disposition et visibilité des icônes du bureau.",
            Self::NotificationArea => "Éléments visibles dans la zone de notification.",
            Self::Start => "Modèle et aperçu du panneau Start.",
            Self::Pills => "Modèle et aperçu des Pills.",
            Self::AltTab => "Présentation du sélecteur de fenêtres.",
            Self::WindowLayouts => "Agencement et disposition des fenêtres.",
            Self::ControlCenter => "Modèle et aperçu du Control Center.",
            Self::Plugins => "Applications épinglées et widgets déclaratifs.",
            Self::Application => "Préférences générales de MultiShell-One.",
            Self::Diagnostics => "Capacités Windows et diagnostics de découverte.",
        }
    }

    pub fn matches_search(self, query: &str) -> bool {
        let query = query.trim();
        query.is_empty()
            || self.title().to_lowercase().contains(&query.to_lowercase())
            || self
                .description()
                .to_lowercase()
                .contains(&query.to_lowercase())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionPath {
    pub profile_id: Id,
    pub desktop_id: Option<Id>,
    pub screen_id: Option<Id>,
    pub element_id: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewHit {
    pub element_id: Id,
    pub kind: ElementKind,
    pub section: SettingsSection,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewScreenFrame {
    pub screen_id: Id,
    pub source_bounds: Rect,
    pub canvas_bounds: Rect,
    pub scale: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VirtualDesktopPreview {
    pub desktop_id: Id,
    pub canvas_bounds: Rect,
    pub screens: Vec<PreviewScreenFrame>,
    pub elements: Vec<PreviewVisualElement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewVisualKind {
    Wallpaper,
    Start,
    Apps,
    Taskbar,
    Pills,
    NotificationArea,
    Widgets,
    Clock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewVisualElement {
    pub screen_id: Id,
    pub kind: PreviewVisualKind,
    pub bounds: Rect,
    pub configured_element_id: Option<Id>,
    pub taskbar_style: Option<TaskbarStyle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewTaskbarIcon {
    pub label: String,
    pub pinned: bool,
    pub running: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPillItem {
    pub label: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewDrawCommand {
    Wallpaper {
        screen_id: Id,
        bounds: Rect,
        source: Option<String>,
        fallback: Rgba,
    },
    Taskbar {
        screen_id: Id,
        bounds: Rect,
        style: TaskbarStyle,
        geometry: TaskbarVisualGeometry,
        icons: Vec<PreviewTaskbarIcon>,
    },
    Start {
        screen_id: Id,
        bounds: Rect,
        enabled: bool,
        compact: bool,
    },
    Pills {
        screen_id: Id,
        bounds: Rect,
        enabled: bool,
        items: Vec<PreviewPillItem>,
    },
    Tray {
        screen_id: Id,
        bounds: Rect,
        enabled: bool,
        show_time: bool,
        show_date: bool,
        hidden_zone: bool,
    },
    SurfaceZone {
        screen_id: Id,
        kind: PreviewVisualKind,
        bounds: Rect,
        fill: Rgba,
    },
    SelectionHalo {
        screen_id: Id,
        bounds: Rect,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRenderScene {
    pub desktop_id: Id,
    pub commands: Vec<PreviewDrawCommand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsNavigation {
    pub selection: SelectionPath,
    pub section: SettingsSection,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewModel {
    pub selection: Option<SelectionPath>,
    pub selected_visual: Option<(Id, PreviewVisualKind)>,
    pub show_unsupported: bool,
    pub taskbar_icons: Vec<PreviewTaskbarIcon>,
}

impl PreviewModel {
    pub fn hit_test(&self, profile: &Profile, x: i32, y: i32) -> Option<PreviewHit> {
        self.hit_test_elements(&profile.elements, x, y)
    }

    pub fn hit_test_surface(
        &self,
        profile: &Profile,
        desktop_id: Id,
        screen_id: Id,
        x: i32,
        y: i32,
    ) -> Option<PreviewHit> {
        let elements = profile.elements_for_surface(desktop_id, screen_id);
        self.hit_test_elements(&elements, x, y)
    }

    fn hit_test_elements(&self, elements: &[Element], x: i32, y: i32) -> Option<PreviewHit> {
        elements
            .iter()
            .rev()
            .find(|element| element.enabled && element.bounds.contains(x, y))
            .map(to_hit)
    }

    pub fn select(&mut self, path: SelectionPath) {
        self.selection = Some(path);
    }

    pub fn set_taskbar_icons(&mut self, icons: Vec<PreviewTaskbarIcon>) {
        self.taskbar_icons = icons;
    }

    pub fn render_scene(
        &self,
        profile: &Profile,
        preview: &VirtualDesktopPreview,
    ) -> PreviewRenderScene {
        let mut commands = Vec::with_capacity(preview.elements.len() + 1);
        for visual in &preview.elements {
            let selected = self.selected_visual == Some((visual.screen_id, visual.kind));
            match visual.kind {
                PreviewVisualKind::Wallpaper => {
                    let source = configured_property(
                        profile,
                        preview.desktop_id,
                        visual.screen_id,
                        visual.configured_element_id,
                        &["path", "source", "wallpaper"],
                    );
                    commands.push(PreviewDrawCommand::Wallpaper {
                        screen_id: visual.screen_id,
                        bounds: visual.bounds,
                        source,
                        fallback: Rgba(27, 35, 52, 255),
                    });
                }
                PreviewVisualKind::Taskbar => {
                    let style = visual
                        .taskbar_style
                        .clone()
                        .unwrap_or(TaskbarStyle::FullWidth);
                    commands.push(PreviewDrawCommand::Taskbar {
                        screen_id: visual.screen_id,
                        bounds: visual.bounds,
                        geometry: preview_taskbar_geometry(
                            profile,
                            preview.desktop_id,
                            visual.screen_id,
                            visual.bounds,
                            style.clone(),
                        ),
                        style,
                        icons: self.taskbar_icons.clone(),
                    });
                }
                PreviewVisualKind::Start => {
                    let element = configured_element(
                        profile,
                        preview.desktop_id,
                        visual.screen_id,
                        visual.configured_element_id,
                    );
                    commands.push(PreviewDrawCommand::Start {
                        screen_id: visual.screen_id,
                        bounds: visual.bounds,
                        enabled: element.as_ref().is_some_and(|element| element.enabled),
                        compact: element
                            .as_ref()
                            .and_then(|element| element.properties.get("start_compact"))
                            .is_some_and(|value| value == "true"),
                    });
                }
                PreviewVisualKind::Pills => commands.push(PreviewDrawCommand::Pills {
                    screen_id: visual.screen_id,
                    bounds: visual.bounds,
                    enabled: configured_element(
                        profile,
                        preview.desktop_id,
                        visual.screen_id,
                        visual.configured_element_id,
                    )
                    .is_some_and(|element| element.enabled),
                    items: pill_items(
                        profile,
                        preview.desktop_id,
                        visual.screen_id,
                        visual.configured_element_id,
                    ),
                }),
                PreviewVisualKind::NotificationArea => {
                    let element = configured_element(
                        profile,
                        preview.desktop_id,
                        visual.screen_id,
                        visual.configured_element_id,
                    );
                    commands.push(PreviewDrawCommand::Tray {
                        screen_id: visual.screen_id,
                        bounds: visual.bounds,
                        enabled: element.as_ref().is_some_and(|element| element.enabled),
                        show_time: property_bool(element.as_ref(), "tray_show_time", true),
                        show_date: property_bool(element.as_ref(), "tray_show_date", true),
                        hidden_zone: property_bool(element.as_ref(), "tray_hidden_zone", true),
                    });
                }
                kind => commands.push(PreviewDrawCommand::SurfaceZone {
                    screen_id: visual.screen_id,
                    kind,
                    bounds: visual.bounds,
                    fill: zone_fill(kind),
                }),
            }
            if selected {
                commands.push(PreviewDrawCommand::SelectionHalo {
                    screen_id: visual.screen_id,
                    bounds: visual.bounds,
                });
            }
        }
        PreviewRenderScene {
            desktop_id: preview.desktop_id,
            commands,
        }
    }

    pub fn activate_visual(
        &mut self,
        profile: &Profile,
        preview: &VirtualDesktopPreview,
        x: i32,
        y: i32,
    ) -> Option<SettingsNavigation> {
        let visual = self.hit_test_visual(preview, x, y)?;
        let section = visual_section(visual.kind);
        let navigation = SettingsNavigation {
            selection: SelectionPath {
                profile_id: profile.id,
                desktop_id: Some(preview.desktop_id),
                screen_id: Some(visual.screen_id),
                element_id: visual.configured_element_id,
            },
            section,
        };
        self.select(navigation.selection.clone());
        self.selected_visual = Some((visual.screen_id, visual.kind));
        Some(navigation)
    }

    pub fn taskbar_layout(
        &self,
        profile: &Profile,
        desktop_id: Id,
        screen: &Screen,
    ) -> TaskbarLayout {
        let elements = profile.elements_for_surface(desktop_id, screen.id);
        let style = elements
            .iter()
            .find_map(|element| match element.kind {
                ElementKind::Taskbar { ref style } if element.enabled => Some(style.clone()),
                _ => None,
            })
            .unwrap_or(TaskbarStyle::FullWidth);
        plan_taskbar_layout(screen, style)
    }

    pub fn desktop_preview(
        &self,
        profile: &Profile,
        snapshot: &Snapshot,
        desktop_id: Id,
        viewport: Rect,
    ) -> Option<VirtualDesktopPreview> {
        let screens = if snapshot.screens.is_empty() {
            &profile.screens
        } else {
            &snapshot.screens
        };
        if screens.is_empty() || viewport.width == 0 || viewport.height == 0 {
            return None;
        }
        let min_x = screens.iter().map(|screen| screen.bounds.x).min()?;
        let min_y = screens.iter().map(|screen| screen.bounds.y).min()?;
        let max_x = screens
            .iter()
            .map(|screen| screen.bounds.x + screen.bounds.width as i32)
            .max()?;
        let max_y = screens
            .iter()
            .map(|screen| screen.bounds.y + screen.bounds.height as i32)
            .max()?;
        let source_width = (max_x - min_x).max(1) as f32;
        let source_height = (max_y - min_y).max(1) as f32;
        let scale = (viewport.width as f32 / source_width)
            .min(viewport.height as f32 / source_height)
            .max(0.01);
        let content_width = (source_width * scale).round() as u32;
        let content_height = (source_height * scale).round() as u32;
        let origin_x = viewport.x + (viewport.width.saturating_sub(content_width) / 2) as i32;
        let origin_y = viewport.y + (viewport.height.saturating_sub(content_height) / 2) as i32;
        let frames: Vec<PreviewScreenFrame> = screens
            .iter()
            .map(|screen| PreviewScreenFrame {
                screen_id: screen.id,
                source_bounds: screen.bounds,
                canvas_bounds: Rect {
                    x: origin_x + ((screen.bounds.x - min_x) as f32 * scale).round() as i32,
                    y: origin_y + ((screen.bounds.y - min_y) as f32 * scale).round() as i32,
                    width: (screen.bounds.width as f32 * scale).round().max(1.0) as u32,
                    height: (screen.bounds.height as f32 * scale).round().max(1.0) as u32,
                },
                scale,
            })
            .collect();
        let mut elements = Vec::new();
        for frame in &frames {
            let surface_elements = profile.elements_for_surface(desktop_id, frame.screen_id);
            let find_id = |matches: fn(&ElementKind) -> bool| {
                surface_elements
                    .iter()
                    .find(|element| element.enabled && matches(&element.kind))
                    .map(|element| element.id)
            };
            let bounds = frame.canvas_bounds;
            let taskbar_height = (bounds.height / 10).max(24).min(bounds.height.max(1));
            let taskbar_width = (bounds.width * 3 / 5).max(1).min(bounds.width.max(1));
            let taskbar = Rect {
                x: bounds.x + bounds.width as i32 / 5,
                y: bounds.y + bounds.height as i32 - taskbar_height as i32,
                width: taskbar_width,
                height: taskbar_height,
            };
            let pill = Rect {
                x: taskbar.x + taskbar.width as i32 / 3,
                y: taskbar.y + 4,
                width: (taskbar.width / 3).max(1),
                height: taskbar.height.saturating_sub(8).max(1),
            };
            let notification = Rect {
                x: taskbar.x + taskbar.width as i32 - taskbar.width as i32 / 4,
                y: taskbar.y + 4,
                width: (taskbar.width / 4).max(1),
                height: taskbar.height.saturating_sub(8).max(1),
            };
            elements.extend([
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::Wallpaper,
                    bounds,
                    configured_element_id: find_id(|kind| matches!(kind, ElementKind::Wallpaper)),
                    taskbar_style: None,
                },
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::Start,
                    bounds: Rect {
                        x: bounds.x + 16,
                        y: taskbar.y + 4,
                        width: 28.min(bounds.width.max(1)),
                        height: taskbar.height.saturating_sub(8).max(1),
                    },
                    configured_element_id: find_id(|kind| matches!(kind, ElementKind::StartPanel)),
                    taskbar_style: None,
                },
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::Apps,
                    bounds: Rect {
                        x: taskbar.x + 12,
                        y: taskbar.y + 4,
                        width: (taskbar.width / 4).max(1),
                        height: taskbar.height.saturating_sub(8).max(1),
                    },
                    configured_element_id: find_id(|kind| matches!(kind, ElementKind::PluginApp)),
                    taskbar_style: None,
                },
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::Taskbar,
                    bounds: taskbar,
                    configured_element_id: find_id(|kind| {
                        matches!(kind, ElementKind::Taskbar { .. })
                    }),
                    taskbar_style: surface_elements.iter().find_map(|element| {
                        if element.enabled {
                            match &element.kind {
                                ElementKind::Taskbar { style } => Some(style.clone()),
                                _ => None,
                            }
                        } else {
                            None
                        }
                    }),
                },
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::Pills,
                    bounds: pill,
                    configured_element_id: find_id(|kind| matches!(kind, ElementKind::Pills)),
                    taskbar_style: None,
                },
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::NotificationArea,
                    bounds: notification,
                    configured_element_id: find_id(|kind| {
                        matches!(kind, ElementKind::NotificationArea)
                    }),
                    taskbar_style: None,
                },
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::Widgets,
                    bounds: Rect {
                        x: bounds.x + bounds.width as i32 - bounds.width as i32 / 3,
                        y: bounds.y + 16,
                        width: (bounds.width / 3).saturating_sub(24).max(1),
                        height: (bounds.height / 5).max(1),
                    },
                    configured_element_id: None,
                    taskbar_style: None,
                },
                PreviewVisualElement {
                    screen_id: frame.screen_id,
                    kind: PreviewVisualKind::Clock,
                    bounds: Rect {
                        x: notification.x + notification.width as i32 / 2,
                        y: notification.y,
                        width: (notification.width / 2).max(1),
                        height: notification.height.max(1),
                    },
                    configured_element_id: None,
                    taskbar_style: None,
                },
            ]);
        }
        Some(VirtualDesktopPreview {
            desktop_id,
            canvas_bounds: Rect {
                x: origin_x,
                y: origin_y,
                width: content_width,
                height: content_height,
            },
            screens: frames,
            elements,
        })
    }

    pub fn hit_test_desktop(
        &self,
        profile: &Profile,
        preview: &VirtualDesktopPreview,
        x: i32,
        y: i32,
    ) -> Option<PreviewHit> {
        let frame = preview
            .screens
            .iter()
            .rev()
            .find(|frame| frame.canvas_bounds.contains(x, y))?;
        let local_x = frame.source_bounds.x
            + ((x - frame.canvas_bounds.x) as f32 / frame.scale).floor() as i32;
        let local_y = frame.source_bounds.y
            + ((y - frame.canvas_bounds.y) as f32 / frame.scale).floor() as i32;
        self.hit_test_surface(
            profile,
            preview.desktop_id,
            frame.screen_id,
            local_x,
            local_y,
        )
        .or_else(|| {
            self.hit_test_surface(
                profile,
                preview.desktop_id,
                frame.screen_id,
                local_x - frame.source_bounds.x,
                local_y - frame.source_bounds.y,
            )
        })
    }

    pub fn hit_test_visual(
        &self,
        preview: &VirtualDesktopPreview,
        x: i32,
        y: i32,
    ) -> Option<PreviewVisualElement> {
        preview
            .elements
            .iter()
            .rev()
            .find(|element| element.bounds.contains(x, y))
            .cloned()
    }
}

fn configured_element(
    profile: &Profile,
    desktop_id: Id,
    screen_id: Id,
    element_id: Option<Id>,
) -> Option<Element> {
    let element_id = element_id?;
    profile
        .elements_for_surface(desktop_id, screen_id)
        .into_iter()
        .find(|element| element.id == element_id)
}

fn property_bool(element: Option<&Element>, name: &str, default: bool) -> bool {
    element
        .and_then(|element| element.properties.get(name))
        .and_then(|value| value.parse::<bool>().ok())
        .unwrap_or(default)
}

fn pill_items(
    profile: &Profile,
    desktop_id: Id,
    screen_id: Id,
    element_id: Option<Id>,
) -> Vec<PreviewPillItem> {
    let Some(element) = configured_element(profile, desktop_id, screen_id, element_id) else {
        return Vec::new();
    };
    [
        ("Météo", "pill_weather"),
        ("Média", "pill_media"),
        ("CPU/RAM", "pill_stats"),
        ("WiFi", "pill_network"),
    ]
    .into_iter()
    .filter_map(|(label, property)| {
        element
            .properties
            .get(property)
            .and_then(|value| value.parse::<bool>().ok())
            .map(|enabled| PreviewPillItem {
                label: label.to_string(),
                enabled,
            })
    })
    .collect()
}

fn preview_taskbar_geometry(
    profile: &Profile,
    desktop_id: Id,
    screen_id: Id,
    bounds: Rect,
    style: TaskbarStyle,
) -> TaskbarVisualGeometry {
    let preview_screen = Screen {
        id: screen_id,
        device_path: String::new(),
        edid_fingerprint: None,
        name: "Preview".to_string(),
        bounds,
        work_area: bounds,
        dpi: 96,
        primary: false,
    };
    let layout: TaskbarLayout = plan_taskbar_layout(&preview_screen, style);
    plan_taskbar_visual_geometry(profile, desktop_id, screen_id, layout, 0)
}

fn configured_property(
    profile: &Profile,
    desktop_id: Id,
    screen_id: Id,
    element_id: Option<Id>,
    names: &[&str],
) -> Option<String> {
    let element_id = element_id?;
    let elements = profile.elements_for_surface(desktop_id, screen_id);
    elements
        .iter()
        .find(|element| element.id == element_id)
        .and_then(|element| {
            names
                .iter()
                .find_map(|name| element.properties.get(*name).cloned())
        })
}

fn zone_fill(kind: PreviewVisualKind) -> Rgba {
    match kind {
        PreviewVisualKind::Start => Rgba(55, 65, 85, 235),
        PreviewVisualKind::Apps => Rgba(79, 70, 229, 235),
        PreviewVisualKind::Pills => Rgba(14, 116, 144, 235),
        PreviewVisualKind::NotificationArea => Rgba(71, 85, 105, 235),
        PreviewVisualKind::Widgets => Rgba(30, 41, 59, 220),
        PreviewVisualKind::Clock => Rgba(15, 23, 42, 235),
        PreviewVisualKind::Wallpaper | PreviewVisualKind::Taskbar => Rgba(0, 0, 0, 0),
    }
}

fn visual_section(kind: PreviewVisualKind) -> SettingsSection {
    match kind {
        PreviewVisualKind::Wallpaper => SettingsSection::Wallpaper,
        PreviewVisualKind::Start => SettingsSection::Start,
        PreviewVisualKind::Apps => SettingsSection::Plugins,
        PreviewVisualKind::Taskbar => SettingsSection::Taskbar,
        PreviewVisualKind::Pills => SettingsSection::Pills,
        PreviewVisualKind::NotificationArea | PreviewVisualKind::Clock => {
            SettingsSection::NotificationArea
        }
        PreviewVisualKind::Widgets => SettingsSection::Plugins,
    }
}

fn to_hit(element: &Element) -> PreviewHit {
    let section = match element.kind {
        ElementKind::Wallpaper => SettingsSection::Wallpaper,
        ElementKind::Taskbar { .. } => SettingsSection::Taskbar,
        ElementKind::DesktopIcons => SettingsSection::Icons,
        ElementKind::NotificationArea => SettingsSection::NotificationArea,
        ElementKind::StartPanel => SettingsSection::Start,
        ElementKind::Pills => SettingsSection::Pills,
        ElementKind::AltTab => SettingsSection::AltTab,
        ElementKind::WindowLayouts => SettingsSection::WindowLayouts,
        ElementKind::ControlCenter => SettingsSection::ControlCenter,
        ElementKind::PluginApp => SettingsSection::Plugins,
    };
    PreviewHit {
        element_id: element.id,
        kind: element.kind.clone(),
        section,
    }
}

#[allow(dead_code)]
fn _selection_bounds(_rect: Rect) {}
