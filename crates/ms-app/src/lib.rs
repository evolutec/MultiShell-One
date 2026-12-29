//! Services d'application : persistance, migration et sauvegarde des profils.

use ms_core::{
    ApplyOperation, ApplyPlan, Profile, SettingsDocument, Snapshot, ValidationError, migrate_json,
};
#[cfg(windows)]
use ms_platform_windows::AppBarWindowEvent;
use ms_platform_windows::ShellApplyProvider;
#[cfg(windows)]
use ms_platform_windows::{FlyoutKind, SurfaceAppBarController};
use redb::{Database, TableDefinition};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarPanel {
    Start,
    Pills,
    NotificationArea,
    ControlCenter,
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskbarInteractionEffect {
    PanelVisibilityChanged { panel: TaskbarPanel, visible: bool },
    PinnedAppLaunchRequested { executable: PathBuf },
}

#[cfg(windows)]
#[derive(Debug, Default)]
pub struct TaskbarInteractionController {
    visible_panel: Option<TaskbarPanel>,
}

#[cfg(windows)]
impl TaskbarInteractionController {
    pub fn visible_panel(&self) -> Option<TaskbarPanel> {
        self.visible_panel
    }

    pub fn handle_event(
        &mut self,
        event: AppBarWindowEvent,
        pinned_executable: Option<&Path>,
    ) -> Result<Option<TaskbarInteractionEffect>, String> {
        let panel = match event {
            AppBarWindowEvent::StartRequested => TaskbarPanel::Start,
            AppBarWindowEvent::PillsRequested => TaskbarPanel::Pills,
            AppBarWindowEvent::NotificationAreaRequested => TaskbarPanel::NotificationArea,
            AppBarWindowEvent::ControlCenterRequested => TaskbarPanel::ControlCenter,
            AppBarWindowEvent::PinnedAppRequested => {
                let executable = pinned_executable
                    .ok_or_else(|| "aucune application épinglée configurée".to_string())?;
                if !executable.is_file() {
                    return Err(format!(
                        "l'application épinglée n'existe pas: {}",
                        executable.display()
                    ));
                }
                return Ok(Some(TaskbarInteractionEffect::PinnedAppLaunchRequested {
                    executable: executable.to_path_buf(),
                }));
            }
            _ => return Ok(None),
        };
        let visible = self.visible_panel != Some(panel);
        self.visible_panel = visible.then_some(panel);
        Ok(Some(TaskbarInteractionEffect::PanelVisibilityChanged {
            panel,
            visible,
        }))
    }

    pub fn close_panel(&mut self) -> Option<TaskbarInteractionEffect> {
        let panel = self.visible_panel.take()?;
        Some(TaskbarInteractionEffect::PanelVisibilityChanged {
            panel,
            visible: false,
        })
    }

    pub fn apply_effect(
        &mut self,
        effect: TaskbarInteractionEffect,
        surface: &mut SurfaceAppBarController,
    ) -> Result<(), String> {
        match effect {
            TaskbarInteractionEffect::PanelVisibilityChanged { panel, visible } => {
                let kind = match panel {
                    TaskbarPanel::Start => FlyoutKind::Start,
                    TaskbarPanel::Pills => FlyoutKind::Pills,
                    TaskbarPanel::NotificationArea => FlyoutKind::NotificationArea,
                    TaskbarPanel::ControlCenter => FlyoutKind::ControlCenter,
                };
                if visible {
                    surface
                        .show_flyout(kind)
                        .map_err(|error| error.to_string())?;
                } else {
                    surface.hide_flyout(kind);
                }
            }
            TaskbarInteractionEffect::PinnedAppLaunchRequested { executable } => {
                std::process::Command::new(executable)
                    .spawn()
                    .map_err(|error| {
                        format!("échec du lancement de l'application épinglée: {error}")
                    })?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("erreur d'accès au stockage: {0}")]
    Io(#[from] io::Error),
    #[error("erreur de migration: {0}")]
    Migration(#[from] ms_core::MigrationError),
    #[error("configuration invalide: {0}")]
    Validation(#[from] ValidationError),
    #[error("le document migré est invalide: {0}")]
    Json(#[from] serde_json::Error),
    #[error("erreur de base embarquée: {0}")]
    Database(String),
}

#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
    backup_dir: PathBuf,
}

impl SettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let backup_dir = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("backups");
        Self { path, backup_dir }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<SettingsDocument, StorageError> {
        let raw = fs::read_to_string(&self.path)?;
        let migrated = migrate_json(&raw)?;
        let document: SettingsDocument = serde_json::from_str(&migrated)?;
        document.validate()?;
        Ok(document)
    }

    pub fn save_atomic(&self, document: &SettingsDocument) -> Result<(), StorageError> {
        document.validate()?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        if self.path.exists() {
            self.create_backup()?;
        }
        let serialized = serde_json::to_string_pretty(document)?;
        let temporary = self
            .path
            .with_extension(format!("tmp-{}", std::process::id()));
        fs::write(&temporary, format!("{serialized}\n"))?;
        replace_file(&temporary, &self.path)?;
        Ok(())
    }

    pub fn create_backup(&self) -> Result<PathBuf, StorageError> {
        fs::create_dir_all(&self.backup_dir)?;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let backup = self.backup_dir.join(format!("settings-{timestamp}.json"));
        fs::copy(&self.path, &backup)?;
        Ok(backup)
    }
}

const STATE_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("state");

/// Stockage local transactionnel pur Rust. Le JSON reste disponible pour
/// import/export et récupération manuelle ; redb devient la source durable.
#[derive(Debug, Clone)]
pub struct EmbeddedStateStore {
    path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SurfaceRuntimeState {
    pub brightness_percent: u8,
    pub refresh_rate_hz: u32,
    pub pinned_tray_indices: Vec<u32>,
}

impl EmbeddedStateStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn database(&self) -> Result<Database, StorageError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        Database::create(&self.path).map_err(|error| StorageError::Database(error.to_string()))
    }

    pub fn save_document(&self, document: &SettingsDocument) -> Result<(), StorageError> {
        document.validate()?;
        let payload = serde_json::to_vec(document)?;
        self.write_payload("settings_document", &payload)
    }

    pub fn load_document(&self) -> Result<Option<SettingsDocument>, StorageError> {
        self.read_payload("settings_document")?
            .map(|payload| {
                let document: SettingsDocument = serde_json::from_slice(&payload)?;
                document.validate()?;
                Ok(document)
            })
            .transpose()
    }

    pub fn save_journal(&self, journal: &ApplyJournal) -> Result<(), StorageError> {
        let payload = serde_json::to_vec(journal)?;
        self.write_payload(&format!("journal:{}", journal.profile_id.value()), &payload)
    }

    pub fn load_journal(
        &self,
        profile_id: ms_core::Id,
    ) -> Result<Option<ApplyJournal>, StorageError> {
        self.read_payload(&format!("journal:{}", profile_id.value()))?
            .map(|payload| Ok(serde_json::from_slice(&payload)?))
            .transpose()
    }

    pub fn save_surface_state(
        &self,
        profile_id: ms_core::Id,
        desktop_id: ms_core::Id,
        screen_id: ms_core::Id,
        state: &SurfaceRuntimeState,
    ) -> Result<(), StorageError> {
        let payload = serde_json::to_vec(state)?;
        self.write_payload(
            &format!(
                "surface:{}:{}:{}",
                profile_id.value(),
                desktop_id.value(),
                screen_id.value()
            ),
            &payload,
        )
    }

    pub fn load_surface_state(
        &self,
        profile_id: ms_core::Id,
        desktop_id: ms_core::Id,
        screen_id: ms_core::Id,
    ) -> Result<Option<SurfaceRuntimeState>, StorageError> {
        self.read_payload(&format!(
            "surface:{}:{}:{}",
            profile_id.value(),
            desktop_id.value(),
            screen_id.value()
        ))?
        .map(|payload| Ok(serde_json::from_slice(&payload)?))
        .transpose()
    }

    fn write_payload(&self, key: &str, payload: &[u8]) -> Result<(), StorageError> {
        let database = self.database()?;
        let transaction = database
            .begin_write()
            .map_err(|error| StorageError::Database(error.to_string()))?;
        {
            let mut table = transaction
                .open_table(STATE_TABLE)
                .map_err(|error| StorageError::Database(error.to_string()))?;
            table
                .insert(key, payload)
                .map_err(|error| StorageError::Database(error.to_string()))?;
        }
        transaction
            .commit()
            .map_err(|error| StorageError::Database(error.to_string()))?;
        Ok(())
    }

    fn read_payload(&self, key: &str) -> Result<Option<Vec<u8>>, StorageError> {
        let database = self.database()?;
        let transaction = database
            .begin_read()
            .map_err(|error| StorageError::Database(error.to_string()))?;
        let table = transaction
            .open_table(STATE_TABLE)
            .map_err(|error| StorageError::Database(error.to_string()))?;
        let value = table
            .get(key)
            .map_err(|error| StorageError::Database(error.to_string()))?;
        Ok(value.map(|value| value.value().to_vec()))
    }
}

pub trait ApplyExecutor {
    fn apply(&mut self, operation: &ApplyOperation) -> Result<(), String>;
    fn rollback(&mut self, operation: &ApplyOperation) -> Result<(), String>;
}

pub struct PlatformApplyExecutor<P> {
    provider: P,
    profile: Profile,
    snapshot: Snapshot,
}

impl<P> PlatformApplyExecutor<P> {
    pub fn new(provider: P, profile: Profile, snapshot: Snapshot) -> Self {
        Self {
            provider,
            profile,
            snapshot,
        }
    }

    pub fn provider(&self) -> &P {
        &self.provider
    }

    pub fn provider_mut(&mut self) -> &mut P {
        &mut self.provider
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
}

impl<P: ShellApplyProvider> ApplyExecutor for PlatformApplyExecutor<P> {
    fn apply(&mut self, operation: &ApplyOperation) -> Result<(), String> {
        self.provider
            .apply_operation(operation, &self.profile, &self.snapshot)
            .map_err(|error| error.to_string())
    }

    fn rollback(&mut self, operation: &ApplyOperation) -> Result<(), String> {
        self.provider
            .rollback_operation(operation, &self.profile, &self.snapshot)
            .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum JournalEntryStatus {
    Pending,
    Applying,
    Applied,
    Failed,
    RolledBack,
    RollbackFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JournalEntry {
    pub operation: ApplyOperation,
    pub status: JournalEntryStatus,
    pub diagnostic: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ApplyJournal {
    pub profile_id: ms_core::Id,
    pub entries: Vec<JournalEntry>,
    pub terminal_diagnostic: Option<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ApplyError {
    #[error("l'opération d'application a échoué: {0}")]
    ApplyFailed(String),
    #[error("le rollback a échoué: {0}")]
    RollbackFailed(String),
}

impl ApplyJournal {
    pub fn from_plan(plan: &ApplyPlan) -> Self {
        Self {
            profile_id: plan.profile_id,
            entries: plan
                .operations
                .iter()
                .cloned()
                .map(|operation| JournalEntry {
                    operation,
                    status: JournalEntryStatus::Pending,
                    diagnostic: None,
                })
                .collect(),
            terminal_diagnostic: None,
        }
    }

    pub fn execute<E: ApplyExecutor>(&mut self, executor: &mut E) -> Result<(), ApplyError> {
        for index in 0..self.entries.len() {
            let operation = self.entries[index].operation.clone();
            self.entries[index].status = JournalEntryStatus::Applying;
            match executor.apply(&operation) {
                Ok(()) => self.entries[index].status = JournalEntryStatus::Applied,
                Err(diagnostic) => {
                    self.entries[index].status = JournalEntryStatus::Failed;
                    self.entries[index].diagnostic = Some(diagnostic.clone());
                    self.terminal_diagnostic = Some(diagnostic.clone());
                    self.rollback_applied(executor)?;
                    return Err(ApplyError::ApplyFailed(diagnostic));
                }
            }
        }
        Ok(())
    }

    pub fn rollback_applied<E: ApplyExecutor>(
        &mut self,
        executor: &mut E,
    ) -> Result<(), ApplyError> {
        for entry in self.entries.iter_mut().rev() {
            if entry.status != JournalEntryStatus::Applied {
                continue;
            }
            match executor.rollback(&entry.operation) {
                Ok(()) => entry.status = JournalEntryStatus::RolledBack,
                Err(diagnostic) => {
                    entry.status = JournalEntryStatus::RollbackFailed;
                    entry.diagnostic = Some(diagnostic.clone());
                    self.terminal_diagnostic = Some(diagnostic.clone());
                    return Err(ApplyError::RollbackFailed(diagnostic));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct ApplyJournalStore {
    path: PathBuf,
}

impl ApplyJournalStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn load(&self) -> Result<ApplyJournal, StorageError> {
        let raw = fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save_atomic(&self, journal: &ApplyJournal) -> Result<(), StorageError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self
            .path
            .with_extension(format!("tmp-{}", std::process::id()));
        let serialized = serde_json::to_string_pretty(journal)?;
        fs::write(&temporary, format!("{serialized}\n"))?;
        replace_file(&temporary, &self.path)?;
        Ok(())
    }
}

fn replace_file(temporary: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(windows)]
    if destination.exists() {
        fs::remove_file(destination)?;
    }
    fs::rename(temporary, destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ms_core::{
        ApplyOperation, Id, Profile, Rect, SCHEMA_VERSION, Screen, SettingsDocument, Snapshot,
        VirtualDesktop, VirtualDesktopSnapshot,
    };

    #[derive(Default)]
    struct MockExecutor {
        applied: Vec<ApplyOperation>,
        rolled_back: Vec<ApplyOperation>,
        fail_at: Option<usize>,
    }

    impl ApplyExecutor for MockExecutor {
        fn apply(&mut self, operation: &ApplyOperation) -> Result<(), String> {
            if self.fail_at == Some(self.applied.len()) {
                return Err("simulation d'échec de backend".into());
            }
            self.applied.push(operation.clone());
            Ok(())
        }

        fn rollback(&mut self, operation: &ApplyOperation) -> Result<(), String> {
            self.rolled_back.push(operation.clone());
            Ok(())
        }
    }

    fn document() -> SettingsDocument {
        SettingsDocument {
            schema_version: SCHEMA_VERSION,
            active_profile: Id::from_u128(1),
            profiles: vec![Profile {
                id: Id::from_u128(1),
                name: "Test".into(),
                desktops: vec![VirtualDesktop {
                    id: Id::from_u128(2),
                    name: "Desktop 1".into(),
                    ordinal: 0,
                }],
                screens: vec![Screen {
                    id: Id::from_u128(3),
                    device_path: "fixture://DISPLAY1".into(),
                    edid_fingerprint: None,
                    name: "Primary".into(),
                    bounds: Rect {
                        x: 0,
                        y: 0,
                        width: 100,
                        height: 100,
                    },
                    work_area: Rect {
                        x: 0,
                        y: 0,
                        width: 100,
                        height: 90,
                    },
                    dpi: 96,
                    primary: true,
                }],
                elements: vec![],
                surfaces: vec![],
            }],
        }
    }

    #[test]
    fn saves_and_loads_a_document() {
        let root =
            std::env::temp_dir().join(format!("multi-shell-one-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = SettingsStore::new(root.join("settings.json"));
        store.save_atomic(&document()).unwrap();
        assert_eq!(store.load().unwrap(), document());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn embedded_store_round_trips_document_and_journal() {
        let root =
            std::env::temp_dir().join(format!("multi-shell-one-redb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = EmbeddedStateStore::new(root.join("state.redb"));
        let settings = document();
        store.save_document(&settings).unwrap();
        assert_eq!(store.load_document().unwrap(), Some(settings));

        let plan = ApplyPlan {
            profile_id: Id::from_u128(1),
            precondition_snapshot: Snapshot {
                captured_at: "redb-test".into(),
                screens: vec![],
                virtual_desktops: VirtualDesktopSnapshot::unsupported(),
                capabilities: Default::default(),
                observed_elements: Vec::new(),
                observed_elements_complete: false,
            },
            operations: vec![],
        };
        let journal = ApplyJournal::from_plan(&plan);
        store.save_journal(&journal).unwrap();
        assert_eq!(store.load_journal(plan.profile_id).unwrap(), Some(journal));
        let surface_state = SurfaceRuntimeState {
            brightness_percent: 72,
            refresh_rate_hz: 144,
            pinned_tray_indices: vec![1, 4, 7],
        };
        store
            .save_surface_state(
                Id::from_u128(1),
                Id::from_u128(2),
                Id::from_u128(3),
                &surface_state,
            )
            .unwrap();
        assert_eq!(
            store
                .load_surface_state(Id::from_u128(1), Id::from_u128(2), Id::from_u128(3))
                .unwrap(),
            Some(surface_state)
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn journal_rolls_back_applied_operations_in_reverse_order() {
        let plan = ApplyPlan {
            profile_id: Id::from_u128(1),
            precondition_snapshot: Snapshot {
                captured_at: "test".into(),
                screens: vec![],
                virtual_desktops: VirtualDesktopSnapshot::unsupported(),
                capabilities: Default::default(),
                observed_elements: Vec::new(),
                observed_elements_complete: false,
            },
            operations: vec![
                ApplyOperation::ConfigureTaskbar {
                    element_id: Id::from_u128(10),
                },
                ApplyOperation::ConfigureSurfaceElement {
                    desktop_id: Id::from_u128(20),
                    screen_id: Id::from_u128(30),
                    element_id: Id::from_u128(11),
                },
            ],
        };
        let mut journal = ApplyJournal::from_plan(&plan);
        let mut executor = MockExecutor {
            fail_at: Some(1),
            ..Default::default()
        };
        assert_eq!(
            journal.execute(&mut executor),
            Err(ApplyError::ApplyFailed(
                "simulation d'échec de backend".into()
            ))
        );
        assert_eq!(executor.applied.len(), 1);
        assert_eq!(executor.rolled_back, executor.applied);
        assert_eq!(journal.entries[0].status, JournalEntryStatus::RolledBack);
        assert_eq!(journal.entries[1].status, JournalEntryStatus::Failed);

        let root =
            std::env::temp_dir().join(format!("multi-shell-one-journal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = ApplyJournalStore::new(root.join("apply-journal.json"));
        store.save_atomic(&journal).unwrap();
        assert_eq!(store.load().unwrap(), journal);
        let _ = fs::remove_dir_all(root);
    }
}
