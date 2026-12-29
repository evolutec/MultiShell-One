//! Adaptateurs Windows. Les mutations du shell ne seront ajoutées qu'après le MVP de découverte.

use ms_core::Snapshot;
#[cfg(windows)]
use ms_core::{Capabilities, Screen};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("la découverte Windows n'est disponible que sur Windows")]
    UnsupportedHost,
}

pub trait PlatformSnapshotProvider {
    fn snapshot(&self) -> Result<Snapshot, PlatformError>;
}

#[derive(Debug, Default)]
pub struct WindowsSnapshotProvider;

impl PlatformSnapshotProvider for WindowsSnapshotProvider {
    fn snapshot(&self) -> Result<Snapshot, PlatformError> {
        discover_snapshot()
    }
}

#[cfg(windows)]
fn discover_snapshot() -> Result<Snapshot, PlatformError> {
    // Le détail Win32 sera ajouté derrière ce port, sans contaminer ms-core.
    Ok(Snapshot {
        captured_at: "runtime".into(),
        screens: Vec::<Screen>::new(),
        capabilities: Capabilities {
            virtual_desktops: true,
            ..Capabilities::default()
        },
    })
}

#[cfg(not(windows))]
fn discover_snapshot() -> Result<Snapshot, PlatformError> {
    Err(PlatformError::UnsupportedHost)
}
