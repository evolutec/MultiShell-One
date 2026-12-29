//! Adaptateurs Windows en lecture seule.
//! Les mutations du shell seront ajoutées derrière des ports distincts.

use ms_core::{Rect, Screen, Snapshot};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("la découverte Windows n'est disponible que sur Windows")]
    UnsupportedHost,
    #[error("l'énumération des moniteurs Windows a échoué (code {0})")]
    Win32(u32),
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
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows::Win32::UI::HiDpi::GetDpiForSystem;

    unsafe extern "system" fn monitor_callback(
        monitor: HMONITOR,
        _dc: HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let screens = &mut *(data.0 as *mut Vec<Screen>);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return BOOL(1);
        }
        let monitor_number = screens.len() + 1;
        let bounds = info.rcMonitor;
        let work = info.rcWork;
        let dpi = GetDpiForSystem();
        screens.push(screen_from_geometry(
            monitor_number as u128,
            format!("monitor://{monitor_number}"),
            format!("Display {monitor_number}"),
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (work.left, work.top, work.right, work.bottom),
            dpi,
            info.dwFlags & 1 != 0,
        ));
        BOOL(1)
    }

    let mut screens = Vec::new();
    let result = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(monitor_callback),
            LPARAM(&mut screens as *mut Vec<Screen> as isize),
        )
    };
    if !result.as_bool() {
        return Err(PlatformError::Win32(
            windows::Win32::Foundation::GetLastError().0,
        ));
    }
    Ok(Snapshot {
        captured_at: unix_timestamp(),
        screens,
        capabilities: ms_core::Capabilities::default(),
    })
}

#[cfg(not(windows))]
fn discover_snapshot() -> Result<Snapshot, PlatformError> {
    Err(PlatformError::UnsupportedHost)
}

#[cfg(test)]
mod tests {
    use super::screen_from_geometry;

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
}
