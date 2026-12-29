//! Contrats UI indépendants du toolkit : preview non destructif et navigation Settings.

use ms_core::{Element, ElementKind, Id, Profile, Rect, Screen, TaskbarStyle};
use ms_platform_windows::{TaskbarLayout, plan_taskbar_layout};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettingsSection {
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

#[derive(Debug, Clone, Default)]
pub struct PreviewModel {
    pub selection: Option<SelectionPath>,
    pub show_unsupported: bool,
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
        self.hit_test_elements(profile.elements_for_surface(desktop_id, screen_id), x, y)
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

    pub fn taskbar_layout(
        &self,
        profile: &Profile,
        desktop_id: Id,
        screen: &Screen,
    ) -> TaskbarLayout {
        let style = profile
            .elements_for_surface(desktop_id, screen.id)
            .iter()
            .find_map(|element| match element.kind {
                ElementKind::Taskbar { ref style } if element.enabled => Some(style.clone()),
                _ => None,
            })
            .unwrap_or(TaskbarStyle::FullWidth);
        plan_taskbar_layout(screen, style)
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
