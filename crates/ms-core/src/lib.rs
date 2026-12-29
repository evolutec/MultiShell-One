//! Domaine pur de MultiShell-One.
//! Aucun type de ce crate ne dépend de Windows ou d'un toolkit graphique.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use thiserror::Error;

pub const SCHEMA_VERSION: u32 = 3;
const LEGACY_SCHEMA_VERSION: u32 = 1;
const NUMERIC_ID_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u128);

impl Id {
    pub const fn from_u128(value: u128) -> Self {
        Self(value)
    }
    pub const fn value(self) -> u128 {
        self.0
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = self.0;
        write!(
            formatter,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            (value >> 96) as u32,
            (value >> 80) as u16,
            (value >> 64) as u16,
            (value >> 48) as u16,
            value & 0x0000_ffff_ffff_ffff
        )
    }
}

impl Serialize for Id {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        let compact = value.replace('-', "");
        if compact.len() != 32 || !compact.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(serde::de::Error::custom("identifiant UUID invalide"));
        }
        u128::from_str_radix(&compact, 16)
            .map(Self)
            .map_err(serde::de::Error::custom)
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
    pub fn is_valid(&self) -> bool {
        self.width > 0 && self.height > 0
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Element {
    pub id: Id,
    pub kind: ElementKind,
    pub bounds: Rect,
    pub enabled: bool,
    pub properties: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceConfig {
    pub desktop_id: Id,
    pub screen_id: Id,
    pub elements: Vec<Element>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenMatch {
    DevicePath,
    EdidFingerprint,
    StableId,
    Geometry,
    NoMatch,
}

impl Screen {
    pub fn match_quality(&self, observed: &Self) -> ScreenMatch {
        if !self.device_path.is_empty() && self.device_path == observed.device_path {
            return ScreenMatch::DevicePath;
        }
        if self.edid_fingerprint.is_some() && self.edid_fingerprint == observed.edid_fingerprint {
            return ScreenMatch::EdidFingerprint;
        }
        if self.id == observed.id {
            return ScreenMatch::StableId;
        }
        if self.bounds == observed.bounds && self.dpi == observed.dpi {
            return ScreenMatch::Geometry;
        }
        ScreenMatch::NoMatch
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualDesktop {
    pub id: Id,
    pub name: String,
    pub ordinal: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupportStatus {
    Available,
    Partial,
    #[default]
    Unsupported,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualDesktopSnapshot {
    pub status: SupportStatus,
    pub desktops: Vec<VirtualDesktop>,
    pub current_desktop: Option<Id>,
    pub diagnostic: Option<String>,
}

impl VirtualDesktopSnapshot {
    pub fn unsupported() -> Self {
        Self {
            status: SupportStatus::Unsupported,
            desktops: Vec::new(),
            current_desktop: None,
            diagnostic: None,
        }
    }

    pub fn unsupported_with_diagnostic(message: impl Into<String>) -> Self {
        Self {
            diagnostic: Some(message.into()),
            ..Self::unsupported()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Id,
    pub name: String,
    pub desktops: Vec<VirtualDesktop>,
    pub screens: Vec<Screen>,
    pub elements: Vec<Element>,
    #[serde(default)]
    pub surfaces: Vec<SurfaceConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsDocument {
    pub schema_version: u32,
    pub active_profile: Id,
    pub profiles: Vec<Profile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub captured_at: String,
    pub screens: Vec<Screen>,
    pub virtual_desktops: VirtualDesktopSnapshot,
    pub capabilities: Capabilities,
    /// Éléments réellement observés par les backends qui savent les lire.
    /// L'absence d'une entrée n'implique pas que l'élément soit désactivé.
    #[serde(default)]
    pub observed_elements: Vec<ObservedElement>,
    /// Vrai seulement si le backend a observé tous les éléments de ce snapshot.
    #[serde(default)]
    pub observed_elements_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedElement {
    pub desktop_id: Option<Id>,
    pub screen_id: Option<Id>,
    pub element: Element,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffStatus {
    Added,
    Removed,
    Modified,
    Unchanged,
    Unobserved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementDiff {
    pub desktop_id: Option<Id>,
    pub screen_id: Option<Id>,
    pub element_id: Id,
    pub desired: Option<Element>,
    pub observed: Option<Element>,
    pub status: DiffStatus,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub monitor_enumeration: bool,
    pub screen_dpi: bool,
    pub virtual_desktops: bool,
    pub current_virtual_desktop: bool,
    pub taskbar_replacement: bool,
    pub dwm_thumbnails: bool,
    pub ui_automation_tray: bool,
    pub dxgi_capture: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApplyOperation {
    SetWallpaper {
        element_id: Id,
    },
    ConfigureTaskbar {
        element_id: Id,
    },
    ConfigureElement {
        element_id: Id,
    },
    SetSurfaceWallpaper {
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
    },
    ConfigureSurfaceTaskbar {
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
    },
    ConfigureSurfaceElement {
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
    },
}

impl ApplyOperation {
    pub fn element_id(&self) -> Id {
        match self {
            Self::SetWallpaper { element_id }
            | Self::ConfigureTaskbar { element_id }
            | Self::ConfigureElement { element_id }
            | Self::SetSurfaceWallpaper { element_id, .. }
            | Self::ConfigureSurfaceTaskbar { element_id, .. }
            | Self::ConfigureSurfaceElement { element_id, .. } => *element_id,
        }
    }

    pub fn surface_target(&self) -> Option<(Id, Id)> {
        match self {
            Self::SetSurfaceWallpaper {
                desktop_id,
                screen_id,
                ..
            }
            | Self::ConfigureSurfaceTaskbar {
                desktop_id,
                screen_id,
                ..
            }
            | Self::ConfigureSurfaceElement {
                desktop_id,
                screen_id,
                ..
            } => Some((*desktop_id, *screen_id)),
            Self::SetWallpaper { .. }
            | Self::ConfigureTaskbar { .. }
            | Self::ConfigureElement { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyPlan {
    pub profile_id: Id,
    pub precondition_snapshot: Snapshot,
    pub operations: Vec<ApplyOperation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    SetElementEnabled {
        profile_id: Id,
        element_id: Id,
        enabled: bool,
    },
    SetTaskbarStyle {
        profile_id: Id,
        element_id: Id,
        style: TaskbarStyle,
    },
    SetSurfaceElementEnabled {
        profile_id: Id,
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
        enabled: bool,
    },
    SetSurfaceTaskbarStyle {
        profile_id: Id,
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
        style: TaskbarStyle,
    },
    SelectProfile {
        profile_id: Id,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    ElementEnabledChanged {
        profile_id: Id,
        element_id: Id,
        enabled: bool,
    },
    TaskbarStyleChanged {
        profile_id: Id,
        element_id: Id,
        style: TaskbarStyle,
    },
    SurfaceElementEnabledChanged {
        profile_id: Id,
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
        enabled: bool,
    },
    SurfaceTaskbarStyleChanged {
        profile_id: Id,
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
        style: TaskbarStyle,
    },
    ActiveProfileChanged {
        profile_id: Id,
    },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ValidationError {
    #[error("le document utilise le schéma {actual}, attendu {expected}")]
    UnsupportedSchema { actual: u32, expected: u32 },
    #[error("le document ne contient aucun profil")]
    NoProfile,
    #[error("le profil doit contenir au moins un bureau virtuel")]
    NoVirtualDesktop,
    #[error("le profil doit contenir au moins un écran")]
    NoScreen,
    #[error("le profil actif est introuvable")]
    ActiveProfileMissing,
    #[error("identifiant dupliqué: {0:?}")]
    DuplicateId(Id),
    #[error("le DPI de l'écran {0:?} est invalide")]
    InvalidDpi(Id),
    #[error("la géométrie de l'écran {0:?} est invalide")]
    InvalidGeometry(Id),
    #[error("le nom du profil ou du bureau est vide")]
    EmptyName,
    #[error("l'élément {element_id:?} est introuvable dans le profil {profile_id:?}")]
    ElementMissing { profile_id: Id, element_id: Id },
    #[error("le profil {0:?} est introuvable")]
    ProfileMissing(Id),
    #[error("l'élément {0:?} n'est pas une taskbar")]
    NotATaskbar(Id),
    #[error("la surface référence un bureau virtuel ou un écran introuvable")]
    SurfaceReferenceMissing,
    #[error("la surface bureau-écran est dupliquée")]
    DuplicateSurface,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationCode {
    UnsupportedSchema,
    NoProfile,
    NoVirtualDesktop,
    NoScreen,
    ActiveProfileMissing,
    DuplicateId,
    InvalidDpi,
    InvalidGeometry,
    EmptyName,
    ElementMissing,
    ProfileMissing,
    NotATaskbar,
    SurfaceReferenceMissing,
    DuplicateSurface,
}

/// Message sans détails internes pour l'interface, associé au diagnostic
/// complet destiné aux logs ou à l'export de diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorReport {
    pub code: ValidationCode,
    pub user_message: String,
    pub diagnostic_message: String,
}

impl ValidationError {
    pub fn report(&self) -> ErrorReport {
        let (code, user_message) = match self {
            Self::UnsupportedSchema { .. } => (
                ValidationCode::UnsupportedSchema,
                "Cette configuration utilise une version qui n’est pas prise en charge.",
            ),
            Self::NoProfile => (
                ValidationCode::NoProfile,
                "La configuration ne contient aucun profil.",
            ),
            Self::NoVirtualDesktop => (
                ValidationCode::NoVirtualDesktop,
                "Ajoutez au moins un bureau virtuel au profil.",
            ),
            Self::NoScreen => (
                ValidationCode::NoScreen,
                "Ajoutez au moins un écran au profil.",
            ),
            Self::ActiveProfileMissing => (
                ValidationCode::ActiveProfileMissing,
                "Le profil actif est introuvable. Choisissez un profil valide.",
            ),
            Self::DuplicateId(_) => (
                ValidationCode::DuplicateId,
                "La configuration contient des identifiants en double.",
            ),
            Self::InvalidDpi(_) => (
                ValidationCode::InvalidDpi,
                "La valeur DPI d’un écran est invalide.",
            ),
            Self::InvalidGeometry(_) => (
                ValidationCode::InvalidGeometry,
                "Les dimensions ou la position d’un écran sont invalides.",
            ),
            Self::EmptyName => (
                ValidationCode::EmptyName,
                "Le nom d’un profil ou d’un bureau ne peut pas être vide.",
            ),
            Self::ElementMissing { .. } => (
                ValidationCode::ElementMissing,
                "L’élément sélectionné n’existe plus dans ce profil.",
            ),
            Self::ProfileMissing(_) => (
                ValidationCode::ProfileMissing,
                "Le profil sélectionné n’existe plus.",
            ),
            Self::NotATaskbar(_) => (
                ValidationCode::NotATaskbar,
                "Cet élément ne peut pas recevoir un réglage de taskbar.",
            ),
            Self::SurfaceReferenceMissing => (
                ValidationCode::SurfaceReferenceMissing,
                "Le bureau ou l’écran ciblé n’existe plus dans ce profil.",
            ),
            Self::DuplicateSurface => (
                ValidationCode::DuplicateSurface,
                "Le profil contient plusieurs réglages pour le même couple bureau/écran.",
            ),
        };
        ErrorReport {
            code,
            user_message: user_message.into(),
            diagnostic_message: self.to_string(),
        }
    }
}

#[derive(Debug, Error)]
pub enum MigrationError {
    #[error("JSON invalide: {0}")]
    Json(#[from] serde_json::Error),
    #[error("schéma source non supporté: {0}")]
    UnsupportedSchema(u32),
    #[error("document migré invalide: {0}")]
    Invalid(#[from] ValidationError),
}

impl SettingsDocument {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ValidationError::UnsupportedSchema {
                actual: self.schema_version,
                expected: SCHEMA_VERSION,
            });
        }
        if self.profiles.is_empty() {
            return Err(ValidationError::NoProfile);
        }
        if !self
            .profiles
            .iter()
            .any(|profile| profile.id == self.active_profile)
        {
            return Err(ValidationError::ActiveProfileMissing);
        }
        let mut ids = HashSet::new();
        for profile in &self.profiles {
            if profile.name.trim().is_empty() {
                return Err(ValidationError::EmptyName);
            }
            if profile.desktops.is_empty() {
                return Err(ValidationError::NoVirtualDesktop);
            }
            if profile.screens.is_empty() {
                return Err(ValidationError::NoScreen);
            }
            for desktop in &profile.desktops {
                if desktop.name.trim().is_empty() {
                    return Err(ValidationError::EmptyName);
                }
            }
            for screen in &profile.screens {
                if screen.dpi == 0 {
                    return Err(ValidationError::InvalidDpi(screen.id));
                }
                if !screen.bounds.is_valid() || !screen.work_area.is_valid() {
                    return Err(ValidationError::InvalidGeometry(screen.id));
                }
            }
            let desktop_ids = profile
                .desktops
                .iter()
                .map(|desktop| desktop.id)
                .collect::<HashSet<_>>();
            let screen_ids = profile
                .screens
                .iter()
                .map(|screen| screen.id)
                .collect::<HashSet<_>>();
            let mut surfaces = HashSet::new();
            for surface in &profile.surfaces {
                if !desktop_ids.contains(&surface.desktop_id)
                    || !screen_ids.contains(&surface.screen_id)
                {
                    return Err(ValidationError::SurfaceReferenceMissing);
                }
                if !surfaces.insert((surface.desktop_id, surface.screen_id)) {
                    return Err(ValidationError::DuplicateSurface);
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
            for surface in &profile.surfaces {
                let mut surface_ids = HashSet::new();
                for element in &surface.elements {
                    if !surface_ids.insert(element.id) {
                        return Err(ValidationError::DuplicateId(element.id));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == self.active_profile)
    }

    fn surface_element_mut(
        profile: &mut Profile,
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
    ) -> Result<&mut Element, ValidationError> {
        if !profile
            .desktops
            .iter()
            .any(|desktop| desktop.id == desktop_id)
            || !profile.screens.iter().any(|screen| screen.id == screen_id)
        {
            return Err(ValidationError::SurfaceReferenceMissing);
        }
        let inherited = profile
            .elements
            .iter()
            .find(|element| element.id == element_id)
            .cloned();
        if !profile
            .surfaces
            .iter()
            .any(|surface| surface.desktop_id == desktop_id && surface.screen_id == screen_id)
        {
            profile.surfaces.push(SurfaceConfig {
                desktop_id,
                screen_id,
                elements: Vec::new(),
            });
        }
        let profile_id = profile.id;
        let surface = profile
            .surfaces
            .iter_mut()
            .find(|surface| surface.desktop_id == desktop_id && surface.screen_id == screen_id)
            .expect("surface créée ou déjà présente");
        if !surface
            .elements
            .iter()
            .any(|element| element.id == element_id)
        {
            if let Some(inherited) = inherited {
                surface.elements.push(inherited);
            }
        }
        surface
            .elements
            .iter_mut()
            .find(|element| element.id == element_id)
            .ok_or(ValidationError::ElementMissing {
                profile_id,
                element_id,
            })
    }

    pub fn apply_command(&mut self, command: Command) -> Result<Event, ValidationError> {
        match command {
            Command::SelectProfile { profile_id } => {
                if !self.profiles.iter().any(|profile| profile.id == profile_id) {
                    return Err(ValidationError::ProfileMissing(profile_id));
                }
                self.active_profile = profile_id;
                Ok(Event::ActiveProfileChanged { profile_id })
            }
            Command::SetElementEnabled {
                profile_id,
                element_id,
                enabled,
            } => {
                let profile = self
                    .profiles
                    .iter_mut()
                    .find(|profile| profile.id == profile_id)
                    .ok_or(ValidationError::ProfileMissing(profile_id))?;
                let element = profile
                    .elements
                    .iter_mut()
                    .find(|element| element.id == element_id)
                    .ok_or(ValidationError::ElementMissing {
                        profile_id,
                        element_id,
                    })?;
                element.enabled = enabled;
                Ok(Event::ElementEnabledChanged {
                    profile_id,
                    element_id,
                    enabled,
                })
            }
            Command::SetTaskbarStyle {
                profile_id,
                element_id,
                style,
            } => {
                let profile = self
                    .profiles
                    .iter_mut()
                    .find(|profile| profile.id == profile_id)
                    .ok_or(ValidationError::ProfileMissing(profile_id))?;
                let element = profile
                    .elements
                    .iter_mut()
                    .find(|element| element.id == element_id)
                    .ok_or(ValidationError::ElementMissing {
                        profile_id,
                        element_id,
                    })?;
                if !matches!(element.kind, ElementKind::Taskbar { .. }) {
                    return Err(ValidationError::NotATaskbar(element_id));
                }
                element.kind = ElementKind::Taskbar {
                    style: style.clone(),
                };
                Ok(Event::TaskbarStyleChanged {
                    profile_id,
                    element_id,
                    style,
                })
            }
            Command::SetSurfaceElementEnabled {
                profile_id,
                desktop_id,
                screen_id,
                element_id,
                enabled,
            } => {
                let profile = self
                    .profiles
                    .iter_mut()
                    .find(|profile| profile.id == profile_id)
                    .ok_or(ValidationError::ProfileMissing(profile_id))?;
                let element =
                    Self::surface_element_mut(profile, desktop_id, screen_id, element_id)?;
                element.enabled = enabled;
                Ok(Event::SurfaceElementEnabledChanged {
                    profile_id,
                    desktop_id,
                    screen_id,
                    element_id,
                    enabled,
                })
            }
            Command::SetSurfaceTaskbarStyle {
                profile_id,
                desktop_id,
                screen_id,
                element_id,
                style,
            } => {
                let profile = self
                    .profiles
                    .iter_mut()
                    .find(|profile| profile.id == profile_id)
                    .ok_or(ValidationError::ProfileMissing(profile_id))?;
                let element =
                    Self::surface_element_mut(profile, desktop_id, screen_id, element_id)?;
                if !matches!(element.kind, ElementKind::Taskbar { .. }) {
                    return Err(ValidationError::NotATaskbar(element_id));
                }
                element.kind = ElementKind::Taskbar {
                    style: style.clone(),
                };
                Ok(Event::SurfaceTaskbarStyleChanged {
                    profile_id,
                    desktop_id,
                    screen_id,
                    element_id,
                    style,
                })
            }
        }
    }

    pub fn build_apply_plan(&self, snapshot: Snapshot) -> Result<ApplyPlan, ValidationError> {
        self.validate()?;
        let profile = self
            .active_profile()
            .ok_or(ValidationError::ActiveProfileMissing)?;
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
        for surface in &profile.surfaces {
            operations.extend(
                surface
                    .elements
                    .iter()
                    .filter(|element| element.enabled)
                    .map(|element| match element.kind {
                        ElementKind::Wallpaper => ApplyOperation::SetSurfaceWallpaper {
                            desktop_id: surface.desktop_id,
                            screen_id: surface.screen_id,
                            element_id: element.id,
                        },
                        ElementKind::Taskbar { .. } => ApplyOperation::ConfigureSurfaceTaskbar {
                            desktop_id: surface.desktop_id,
                            screen_id: surface.screen_id,
                            element_id: element.id,
                        },
                        _ => ApplyOperation::ConfigureSurfaceElement {
                            desktop_id: surface.desktop_id,
                            screen_id: surface.screen_id,
                            element_id: element.id,
                        },
                    }),
            );
        }
        operations.sort_by_key(|op| match op {
            ApplyOperation::SetWallpaper { element_id }
            | ApplyOperation::ConfigureTaskbar { element_id }
            | ApplyOperation::ConfigureElement { element_id } => (0, 0, 0, element_id.value()),
            ApplyOperation::SetSurfaceWallpaper {
                desktop_id,
                screen_id,
                element_id,
            }
            | ApplyOperation::ConfigureSurfaceTaskbar {
                desktop_id,
                screen_id,
                element_id,
            }
            | ApplyOperation::ConfigureSurfaceElement {
                desktop_id,
                screen_id,
                element_id,
            } => (1, desktop_id.value(), screen_id.value(), element_id.value()),
        });
        Ok(ApplyPlan {
            profile_id: profile.id,
            precondition_snapshot: snapshot,
            operations,
        })
    }
}

impl Profile {
    /// Résout l'héritage profil → couple bureau/écran. Les éléments explicites
    /// de la surface remplacent ceux du profil qui portent le même identifiant.
    pub fn elements_for_surface(&self, desktop_id: Id, screen_id: Id) -> Vec<Element> {
        let mut elements = self.elements.clone();
        if let Some(surface) = self
            .surfaces
            .iter()
            .find(|surface| surface.desktop_id == desktop_id && surface.screen_id == screen_id)
        {
            for override_element in &surface.elements {
                if let Some(inherited) = elements
                    .iter_mut()
                    .find(|element| element.id == override_element.id)
                {
                    *inherited = override_element.clone();
                } else {
                    elements.push(override_element.clone());
                }
            }
        }
        elements
    }

    /// Supprime le remplacement local et fait réapparaître la valeur héritée.
    pub fn reset_surface_override(
        &mut self,
        desktop_id: Id,
        screen_id: Id,
        element_id: Id,
    ) -> bool {
        let Some(surface) = self
            .surfaces
            .iter_mut()
            .find(|surface| surface.desktop_id == desktop_id && surface.screen_id == screen_id)
        else {
            return false;
        };
        let original_len = surface.elements.len();
        surface.elements.retain(|element| element.id != element_id);
        surface.elements.len() != original_len
    }

    /// Compare l'état désiré du profil à ce que le snapshot a effectivement
    /// observé. Les éléments absents du snapshot sont marqués `Unobserved`.
    pub fn diff(&self, snapshot: &Snapshot) -> Vec<ElementDiff> {
        type DiffKey = (Option<Id>, Option<Id>, Id);

        let mut desired = BTreeMap::<DiffKey, Element>::new();
        for element in &self.elements {
            desired.insert((None, None, element.id), element.clone());
        }
        for surface in &self.surfaces {
            for element in self.elements_for_surface(surface.desktop_id, surface.screen_id) {
                desired.insert(
                    (
                        Some(surface.desktop_id),
                        Some(surface.screen_id),
                        element.id,
                    ),
                    element,
                );
            }
        }

        let mut observed = BTreeMap::<DiffKey, Element>::new();
        for entry in &snapshot.observed_elements {
            observed.insert(
                (entry.desktop_id, entry.screen_id, entry.element.id),
                entry.element.clone(),
            );
        }

        let keys = desired
            .keys()
            .chain(observed.keys())
            .copied()
            .collect::<std::collections::BTreeSet<_>>();

        keys.into_iter()
            .map(|(desktop_id, screen_id, element_id)| {
                let wanted = desired.get(&(desktop_id, screen_id, element_id)).cloned();
                let actual = observed.get(&(desktop_id, screen_id, element_id)).cloned();
                let status = match (&wanted, &actual) {
                    (Some(_), None) if snapshot.observed_elements_complete => DiffStatus::Added,
                    (Some(_), None) => DiffStatus::Unobserved,
                    (None, Some(_)) => DiffStatus::Removed,
                    (Some(wanted), Some(actual)) if wanted == actual => DiffStatus::Unchanged,
                    (Some(_), Some(_)) => DiffStatus::Modified,
                    (None, None) => unreachable!("la clé vient d'une des deux collections"),
                };
                ElementDiff {
                    desktop_id,
                    screen_id,
                    element_id,
                    desired: wanted,
                    observed: actual,
                    status,
                }
            })
            .collect()
    }
}

/// Migre un document JSON de la version 1 ou 2 vers la version courante.
/// La fonction retourne un JSON canonique validé et ne modifie jamais l'entrée.
pub fn migrate_json(input: &str) -> Result<String, MigrationError> {
    let mut value: Value = serde_json::from_str(input)?;
    let version = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .unwrap_or(LEGACY_SCHEMA_VERSION as u64) as u32;
    match version {
        LEGACY_SCHEMA_VERSION | NUMERIC_ID_SCHEMA_VERSION => migrate_numeric_ids(&mut value),
        SCHEMA_VERSION => {}
        other => return Err(MigrationError::UnsupportedSchema(other)),
    }
    value["schema_version"] = Value::from(SCHEMA_VERSION);
    let document: SettingsDocument = serde_json::from_value(value)?;
    document.validate()?;
    Ok(serde_json::to_string_pretty(&document)?)
}

fn migrate_numeric_ids(value: &mut Value) {
    match value {
        Value::Array(values) => values.iter_mut().for_each(migrate_numeric_ids),
        Value::Object(object) => {
            for (key, value) in object.iter_mut() {
                if (key == "id" || key.ends_with("_id")) && value.is_number() {
                    let number = match value {
                        Value::Number(number) => number.to_string().parse::<u128>().ok(),
                        _ => None,
                    };
                    if let Some(number) = number {
                        *value = Value::String(Id::from_u128(number).to_string());
                    }
                } else {
                    migrate_numeric_ids(value);
                }
            }
        }
        _ => {}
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
                surfaces: vec![],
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
            virtual_desktops: VirtualDesktopSnapshot::unsupported(),
            capabilities: Capabilities::default(),
            observed_elements: Vec::new(),
            observed_elements_complete: false,
        };
        assert_eq!(
            doc.build_apply_plan(snap.clone())
                .unwrap()
                .precondition_snapshot,
            snap
        );
    }

    #[test]
    fn plans_include_surface_operations_after_global_operations() {
        let mut doc = sample();
        let profile = doc.profiles.first_mut().unwrap();
        profile.elements.push(Element {
            id: Id::from_u128(4),
            kind: ElementKind::Taskbar {
                style: TaskbarStyle::Classic,
            },
            bounds: Rect {
                x: 0,
                y: 1000,
                width: 1920,
                height: 80,
            },
            enabled: true,
            properties: BTreeMap::new(),
        });
        profile.surfaces.push(SurfaceConfig {
            desktop_id: Id::from_u128(3),
            screen_id: Id::from_u128(2),
            elements: vec![Element {
                id: Id::from_u128(5),
                kind: ElementKind::Wallpaper,
                bounds: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1040,
                },
                enabled: true,
                properties: BTreeMap::new(),
            }],
        });
        let snapshot = Snapshot {
            captured_at: "test".into(),
            screens: vec![],
            virtual_desktops: VirtualDesktopSnapshot::unsupported(),
            capabilities: Capabilities::default(),
            observed_elements: Vec::new(),
            observed_elements_complete: false,
        };
        let operations = doc.build_apply_plan(snapshot).unwrap().operations;
        assert_eq!(operations.len(), 2);
        assert!(matches!(
            operations[0],
            ApplyOperation::ConfigureTaskbar { element_id } if element_id == Id::from_u128(4)
        ));
        assert!(matches!(
            operations[1],
            ApplyOperation::SetSurfaceWallpaper {
                desktop_id,
                screen_id,
                element_id
            } if desktop_id == Id::from_u128(3)
                && screen_id == Id::from_u128(2)
                && element_id == Id::from_u128(5)
        ));
    }

    #[test]
    fn migrates_schema_one() {
        let mut value = serde_json::to_value(sample()).unwrap();
        value["schema_version"] = Value::from(LEGACY_SCHEMA_VERSION);
        let migrated = migrate_json(&serde_json::to_string(&value).unwrap()).unwrap();
        assert_eq!(
            serde_json::from_str::<SettingsDocument>(&migrated)
                .unwrap()
                .schema_version,
            SCHEMA_VERSION
        );
    }

    #[test]
    fn applies_taskbar_command() {
        let mut doc = sample();
        let profile = doc.profiles.first_mut().unwrap();
        profile.elements.push(Element {
            id: Id::from_u128(4),
            kind: ElementKind::Taskbar {
                style: TaskbarStyle::Classic,
            },
            bounds: Rect {
                x: 0,
                y: 1000,
                width: 1920,
                height: 80,
            },
            enabled: true,
            properties: BTreeMap::new(),
        });
        let event = doc
            .apply_command(Command::SetTaskbarStyle {
                profile_id: Id::from_u128(1),
                element_id: Id::from_u128(4),
                style: TaskbarStyle::NotchedPill,
            })
            .unwrap();
        assert_eq!(
            event,
            Event::TaskbarStyleChanged {
                profile_id: Id::from_u128(1),
                element_id: Id::from_u128(4),
                style: TaskbarStyle::NotchedPill
            }
        );
    }

    #[test]
    fn surface_commands_clone_fallback_without_mutating_other_surfaces() {
        let mut doc = sample();
        let profile = doc.profiles.first_mut().unwrap();
        profile.elements.push(Element {
            id: Id::from_u128(4),
            kind: ElementKind::Taskbar {
                style: TaskbarStyle::Classic,
            },
            bounds: Rect {
                x: 0,
                y: 1000,
                width: 1920,
                height: 80,
            },
            enabled: true,
            properties: BTreeMap::new(),
        });
        let desktop_id = Id::from_u128(3);
        let screen_id = Id::from_u128(2);
        let event = doc
            .apply_command(Command::SetSurfaceTaskbarStyle {
                profile_id: Id::from_u128(1),
                desktop_id,
                screen_id,
                element_id: Id::from_u128(4),
                style: TaskbarStyle::NotchedPill,
            })
            .unwrap();
        assert_eq!(
            event,
            Event::SurfaceTaskbarStyleChanged {
                profile_id: Id::from_u128(1),
                desktop_id,
                screen_id,
                element_id: Id::from_u128(4),
                style: TaskbarStyle::NotchedPill,
            }
        );
        assert!(matches!(
            doc.profiles[0].elements[0].kind,
            ElementKind::Taskbar {
                style: TaskbarStyle::Classic
            }
        ));
        assert!(matches!(
            doc.profiles[0].surfaces[0].elements[0].kind,
            ElementKind::Taskbar {
                style: TaskbarStyle::NotchedPill
            }
        ));

        let event = doc
            .apply_command(Command::SetSurfaceElementEnabled {
                profile_id: Id::from_u128(1),
                desktop_id,
                screen_id,
                element_id: Id::from_u128(4),
                enabled: false,
            })
            .unwrap();
        assert_eq!(
            event,
            Event::SurfaceElementEnabledChanged {
                profile_id: Id::from_u128(1),
                desktop_id,
                screen_id,
                element_id: Id::from_u128(4),
                enabled: false,
            }
        );
        assert!(!doc.profiles[0].surfaces[0].elements[0].enabled);
        assert!(doc.profiles[0].elements[0].enabled);
    }
}
