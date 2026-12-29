//! Adaptateurs Windows en lecture seule.
//! Les mutations du shell seront ajoutées derrière des ports distincts.

use ms_core::SupportStatus;
use ms_core::{ApplyOperation, Rect, Screen, Snapshot, VirtualDesktopSnapshot};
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
    fn apply_operation(&mut self, operation: &ApplyOperation) -> Result<(), PlatformError>;
    fn rollback_operation(&mut self, operation: &ApplyOperation) -> Result<(), PlatformError>;
}

#[derive(Debug, Default)]
pub struct WindowsShellApplyProvider;

impl ShellApplyProvider for WindowsShellApplyProvider {
    fn apply_operation(&mut self, operation: &ApplyOperation) -> Result<(), PlatformError> {
        Err(PlatformError::MutationUnsupported(format!(
            "opération {:?}, cible {:?}, élément {:?}",
            operation,
            operation.surface_target(),
            operation.element_id()
        )))
    }

    fn rollback_operation(&mut self, operation: &ApplyOperation) -> Result<(), PlatformError> {
        Err(PlatformError::MutationUnsupported(format!(
            "rollback de l'opération {:?}, cible {:?}, élément {:?}",
            operation,
            operation.surface_target(),
            operation.element_id()
        )))
    }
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
        26100 => VirtualDesktopBackend::Windows11_26100_2605,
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
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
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
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            return BOOL(1);
        }
        let monitor_number = screens.len() + 1;
        let bounds = info.rcMonitor;
        let work = info.rcWork;
        let dpi = unsafe { GetDpiForSystem() };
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
    let virtual_desktops = WindowsVirtualDesktopProvider.snapshot()?;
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
        VirtualDesktopBackend, VirtualDesktopProvider, WindowsBuild, WindowsVirtualDesktopProvider,
        screen_from_geometry, select_virtual_desktop_backend, validated_virtual_desktop_status,
    };
    use ms_core::SupportStatus;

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

    #[cfg(not(windows))]
    #[test]
    fn reports_virtual_desktops_as_unavailable_off_windows() {
        let result = WindowsVirtualDesktopProvider.snapshot();
        assert!(result.is_err());
        assert_eq!(SupportStatus::default(), SupportStatus::Unsupported);
    }
}
