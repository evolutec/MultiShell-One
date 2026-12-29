//! Domaine pur de MultiShell-One.
//! Aucun type de ce crate ne dépend de Windows ou d'un toolkit graphique.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Id(u128);

impl Id {
    pub const fn from_u128(value: u128) -> Self {
        Self(value)
    }
    pub const fn value(self) -> u128 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x
            && y >= self.y
            && x < self.x + self.width as i32
            && y < self.y + self.height as i32
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarStyle {
    FullWidth,
    Dock,
    Pill,
    NotchedPill,
    Classic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementKind {
    Wallpaper,
    Taskbar { style: TaskbarStyle },
    DesktopIcons,
    NotificationArea,
    StartPanel,
    Pills,
    AltTab,
    WindowLayouts,
    ControlCenter,
    PluginApp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub id: Id,
    pub kind: ElementKind,
    pub bounds: Rect,
    pub enabled: bool,
    pub properties: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub id: Id,
    pub device_path: String,
    pub edid_fingerprint: Option<String>,
    pub name: String,
    pub bounds: Rect,
    pub work_area: Rect,
    pub dpi: u32,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualDesktop {
    pub id: Id,
    pub name: String,
    pub ordinal: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Id,
    pub name: String,
    pub desktops: Vec<VirtualDesktop>,
    pub screens: Vec<Screen>,
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsDocument {
    pub schema_version: u32,
    pub active_profile: Id,
    pub profiles: Vec<Profile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub captured_at: String,
    pub screens: Vec<Screen>,
    pub capabilities: Capabilities,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub virtual_desktops: bool,
    pub taskbar_replacement: bool,
    pub dwm_thumbnails: bool,
    pub ui_automation_tray: bool,
    pub dxgi_capture: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApplyOperation {
    SetWallpaper { element_id: Id },
    ConfigureTaskbar { element_id: Id },
    ConfigureElement { element_id: Id },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyPlan {
    pub profile_id: Id,
    pub precondition_snapshot: Snapshot,
    pub operations: Vec<ApplyOperation>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ValidationError {
    #[error("le document utilise le schéma {actual}, attendu {expected}")]
    UnsupportedSchema { actual: u32, expected: u32 },
    #[error("le profil doit contenir au moins un bureau virtuel")]
    NoVirtualDesktop,
    #[error("le profil doit contenir au moins un écran")]
    NoScreen,
    #[error("identifiant dupliqué: {0:?}")]
    DuplicateId(Id),
    #[error("le DPI de l'écran {0:?} est invalide")]
    InvalidDpi(Id),
}

impl SettingsDocument {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ValidationError::UnsupportedSchema {
                actual: self.schema_version,
                expected: SCHEMA_VERSION,
            });
        }
        let mut ids = std::collections::HashSet::new();
        for profile in &self.profiles {
            if profile.desktops.is_empty() {
                return Err(ValidationError::NoVirtualDesktop);
            }
            if profile.screens.is_empty() {
                return Err(ValidationError::NoScreen);
            }
            for screen in &profile.screens {
                if screen.dpi == 0 {
                    return Err(ValidationError::InvalidDpi(screen.id));
                }
            }
            for id in profile
                .desktops
                .iter()
                .map(|v| v.id)
                .chain(profile.screens.iter().map(|s| s.id))
                .chain(profile.elements.iter().map(|e| e.id))
            {
                if !ids.insert(id) {
                    return Err(ValidationError::DuplicateId(id));
                }
            }
        }
        Ok(())
    }

    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == self.active_profile)
    }

    pub fn build_apply_plan(&self, snapshot: Snapshot) -> Result<ApplyPlan, ValidationError> {
        self.validate()?;
        let profile = self.active_profile().ok_or(ValidationError::NoScreen)?;
        let mut operations = profile
            .elements
            .iter()
            .filter(|e| e.enabled)
            .map(|e| match e.kind {
                ElementKind::Wallpaper => ApplyOperation::SetWallpaper { element_id: e.id },
                ElementKind::Taskbar { .. } => {
                    ApplyOperation::ConfigureTaskbar { element_id: e.id }
                }
                _ => ApplyOperation::ConfigureElement { element_id: e.id },
            })
            .collect::<Vec<_>>();
        operations.sort_by_key(|op| match op {
            ApplyOperation::SetWallpaper { element_id }
            | ApplyOperation::ConfigureTaskbar { element_id }
            | ApplyOperation::ConfigureElement { element_id } => element_id.value(),
        });
        Ok(ApplyPlan {
            profile_id: profile.id,
            precondition_snapshot: snapshot,
            operations,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> SettingsDocument {
        let screen = Screen {
            id: Id::from_u128(2),
            device_path: "DISPLAY1".into(),
            edid_fingerprint: None,
            name: "Primary".into(),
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
        SettingsDocument {
            schema_version: SCHEMA_VERSION,
            active_profile: Id::from_u128(1),
            profiles: vec![Profile {
                id: Id::from_u128(1),
                name: "Default".into(),
                desktops: vec![VirtualDesktop {
                    id: Id::from_u128(3),
                    name: "Desktop 1".into(),
                    ordinal: 0,
                }],
                screens: vec![screen],
                elements: vec![],
            }],
        }
    }
    #[test]
    fn validates_minimal_profile() {
        assert!(sample().validate().is_ok());
    }
    #[test]
    fn plans_are_deterministic() {
        let doc = sample();
        let snap = Snapshot {
            captured_at: "test".into(),
            screens: vec![],
            capabilities: Capabilities::default(),
        };
        assert_eq!(
            doc.build_apply_plan(snap.clone())
                .unwrap()
                .precondition_snapshot,
            snap
        );
    }
}
