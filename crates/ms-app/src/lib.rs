//! Services d'application : persistance, migration et sauvegarde des profils.

use ms_core::{SettingsDocument, ValidationError, migrate_json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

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
    use ms_core::{Id, Profile, Rect, SCHEMA_VERSION, Screen, SettingsDocument, VirtualDesktop};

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
}
