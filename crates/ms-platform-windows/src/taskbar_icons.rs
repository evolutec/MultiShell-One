//! Découverte des icônes de la taskbar native Windows 11 :
//! - applications épinglées dans `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\*.lnk`
//! - fenêtres applicatives en cours d'exécution éligibles à la taskbar.

#[cfg(windows)]
use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::Arc;

/// Handle d'icône Win32 possédé et détruit automatiquement lorsque la dernière
/// référence est libérée.
#[derive(Debug)]
pub struct OwnedIcon {
    raw: isize,
}

impl OwnedIcon {
    #[cfg(windows)]
    pub fn from_raw(hicon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<Self> {
        if hicon.is_invalid() {
            None
        } else {
            Some(Self {
                raw: hicon.0 as isize,
            })
        }
    }

    #[cfg(windows)]
    pub fn as_hicon(&self) -> windows::Win32::UI::WindowsAndMessaging::HICON {
        windows::Win32::UI::WindowsAndMessaging::HICON(self.raw as *mut core::ffi::c_void)
    }

    pub fn raw(&self) -> isize {
        self.raw
    }
}

#[cfg(windows)]
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if self.raw != 0 {
            let hicon =
                windows::Win32::UI::WindowsAndMessaging::HICON(self.raw as *mut core::ffi::c_void);
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(hicon);
            }
        }
    }
}

/// Représente une icône native de la taskbar Windows 11 (épinglée, active ou les deux).
#[derive(Debug, Clone)]
pub struct NativeTaskbarIcon {
    pub label: String,
    pub executable: Option<PathBuf>,
    pub shortcut_path: Option<PathBuf>,
    pub hwnd: Option<isize>,
    pub pinned: bool,
    pub running: bool,
    pub active: bool,
    #[cfg(windows)]
    pub icon: Option<Arc<OwnedIcon>>,
    #[cfg(not(windows))]
    pub icon: Option<()>,
}

impl PartialEq for NativeTaskbarIcon {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label
            && self.executable == other.executable
            && self.shortcut_path == other.shortcut_path
            && self.hwnd == other.hwnd
            && self.pinned == other.pinned
            && self.running == other.running
            && self.active == other.active
    }
}

impl Eq for NativeTaskbarIcon {}

/// Signature légère des entrées (sans comparer les `HICON`) pour éviter les
/// rafraîchissements / repeints inutiles.
pub fn taskbar_icon_signature(
    icons: &[NativeTaskbarIcon],
) -> Vec<(String, bool, bool, Option<isize>)> {
    icons
        .iter()
        .map(|item| (item.label.clone(), item.pinned, item.active, item.hwnd))
        .collect()
}

/// Découvre les icônes épinglées puis les fenêtres en cours d'exécution sur Windows 11.
#[cfg(windows)]
pub fn discover_native_taskbar_icons() -> Vec<NativeTaskbarIcon> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let mut entries = discover_pinned_taskbar_icons();
    let mut exe_to_index: HashMap<String, usize> = HashMap::new();
    let mut filename_to_index: HashMap<String, usize> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(exe) = entry.executable.as_ref() {
            exe_to_index.insert(normalize_path_key(exe), index);
            if let Some(name) = executable_filename_key(exe) {
                filename_to_index.entry(name).or_insert(index);
            }
        }
    }

    let foreground = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    let foreground_raw = if foreground.is_invalid() {
        None
    } else {
        Some(foreground.0 as isize)
    };

    let mut running_windows = discover_running_taskbar_windows(foreground_raw);
    // EnumWindows renvoie les fenêtres dans l'ordre Z (qui change à chaque
    // focus/réduction). On trie de façon stable pour éviter les permutations.
    running_windows.sort_by(|a, b| {
        let a_key = a
            .executable
            .as_deref()
            .map(normalize_path_key)
            .unwrap_or_else(|| a.label.to_ascii_lowercase());
        let b_key = b
            .executable
            .as_deref()
            .map(normalize_path_key)
            .unwrap_or_else(|| b.label.to_ascii_lowercase());
        a_key.cmp(&b_key).then_with(|| a.hwnd.cmp(&b.hwnd))
    });
    for window in running_windows {
        let exe_key = window.executable.as_deref().map(normalize_path_key);
        let filename_key = window
            .executable
            .as_deref()
            .and_then(executable_filename_key);
        let matched_index = exe_key
            .as_deref()
            .and_then(|key| exe_to_index.get(key).copied())
            .or_else(|| {
                filename_key
                    .as_deref()
                    .and_then(|name| filename_to_index.get(name).copied())
            })
            .or_else(|| {
                entries.iter().position(|entry| {
                    entry.pinned
                        && matches_pinned_label(
                            &entry.label,
                            &window.label,
                            filename_key.as_deref(),
                        )
                })
            });
        if let Some(index) = matched_index {
            let entry = &mut entries[index];
            entry.running = true;
            if entry.hwnd.is_none() || window.active {
                entry.hwnd = window.hwnd;
            }
            if window.active {
                entry.active = true;
            }
            if let Some(window_icon) = window.icon {
                entry.icon = Some(window_icon);
            }
            continue;
        }
        let next_index = entries.len();
        if let Some(key) = exe_key {
            exe_to_index.insert(key, next_index);
        }
        if let Some(name) = filename_key {
            filename_to_index.entry(name).or_insert(next_index);
        }
        entries.push(window);
    }

    entries
}

#[cfg(not(windows))]
pub fn discover_native_taskbar_icons() -> Vec<NativeTaskbarIcon> {
    Vec::new()
}

/// Bascule l'état d'une fenêtre Win32 : la réduit dans la taskbar si elle est
/// visible à l'écran, sinon la restaure et la place au premier plan.
#[cfg(windows)]
pub fn toggle_window_minimize_restore(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindowVisible, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        } else {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
pub fn toggle_window_minimize_restore(_hwnd_raw: isize) {}

/// Active/bascule la fenêtre associée (réduit si visible, restaure si réduite)
/// ou lance le raccourci épinglé.
#[cfg(windows)]
pub fn activate_or_launch_taskbar_icon(entry: &NativeTaskbarIcon) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    if let Some(hwnd_raw) = entry.hwnd {
        toggle_window_minimize_restore(hwnd_raw);
        return Ok(());
    }

    let path = entry
        .shortcut_path
        .as_deref()
        .or(entry.executable.as_deref())
        .ok_or_else(|| "aucune cible de lancement associée à cette icône".to_string())?;
    let wide_path = to_wide_null(&path.to_string_lossy());
    let wide_open = to_wide_null("open");
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(wide_open.as_ptr()),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (result.0 as isize) <= 32 {
        return Err(format!(
            "échec du lancement de '{}' (code {})",
            path.display(),
            result.0 as isize
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn activate_or_launch_taskbar_icon(_entry: &NativeTaskbarIcon) -> Result<(), String> {
    Err("l'activation des icônes taskbar n'est disponible que sur Windows".into())
}

#[cfg(windows)]
fn normalize_path_key(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase()
}

#[cfg(windows)]
fn executable_filename_key(path: &std::path::Path) -> Option<String> {
    let raw = path.to_string_lossy().replace('/', "\\");
    raw.rsplit('\\')
        .next()
        .filter(|name| !name.is_empty())
        .map(|name| name.to_ascii_lowercase())
}

#[cfg(windows)]
fn matches_pinned_label(pinned_label: &str, window_label: &str, exe_name: Option<&str>) -> bool {
    let pinned = pinned_label.trim().to_ascii_lowercase();
    let window = window_label.trim().to_ascii_lowercase();
    let exe = exe_name.unwrap_or("");
    let exe_stem = exe.strip_suffix(".exe").unwrap_or(exe);

    if pinned.is_empty() {
        return false;
    }

    // Correspondances courantes pour les raccourcis Shell/Win11 dont GetPath() est vide.
    let known_match = matches!(
        (pinned.as_str(), exe),
        ("explorateur de fichiers" | "file explorer", "explorer.exe")
            | ("google chrome", "chrome.exe")
            | ("visual studio code", "code.exe")
            | ("microsoft edge", "msedge.exe")
            | ("mozilla firefox", "firefox.exe")
            | ("windows terminal" | "terminal", "windowsterminal.exe")
            | ("bloc-notes" | "notepad", "notepad.exe")
    );
    if known_match {
        return true;
    }

    // Repli générique : le nom du raccourci est dans le titre de la fenêtre
    // ou correspond au nom de l'exécutable.
    (!exe_stem.is_empty() && (pinned == exe_stem || pinned.contains(exe_stem)))
        || (!window.is_empty() && window.contains(&pinned))
}

#[cfg(windows)]
fn to_wide_null(text: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn discover_pinned_taskbar_icons() -> Vec<NativeTaskbarIcon> {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    let pinned_dir = PathBuf::from(appdata)
        .join("Microsoft")
        .join("Internet Explorer")
        .join("Quick Launch")
        .join("User Pinned")
        .join("TaskBar");

    let Ok(read_dir) = std::fs::read_dir(&pinned_dir) else {
        return Vec::new();
    };

    let mut lnk_paths: Vec<PathBuf> = read_dir
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        })
        .collect();
    lnk_paths.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    });

    lnk_paths
        .into_iter()
        .map(|shortcut_path| {
            let label = shortcut_path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "App".into());
            let executable = resolve_shortcut_target(&shortcut_path);
            let icon = executable
                .as_deref()
                .and_then(extract_file_icon)
                .or_else(|| extract_shortcut_icon_no_overlay(&shortcut_path))
                .or_else(|| extract_file_icon(&shortcut_path));
            NativeTaskbarIcon {
                label,
                executable,
                shortcut_path: Some(shortcut_path),
                hwnd: None,
                pinned: true,
                running: false,
                active: false,
                icon,
            }
        })
        .collect()
}

#[cfg(windows)]
fn resolve_shortcut_target(shortcut_path: &std::path::Path) -> Option<PathBuf> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink};
    use windows::core::{Interface, PCWSTR};

    let shell_link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = shell_link.cast().ok()?;
    let wide_path = to_wide_null(&shortcut_path.to_string_lossy());
    unsafe {
        persist.Load(PCWSTR(wide_path.as_ptr()), STGM_READ).ok()?;
    }

    let mut buffer = [0u16; 1024];
    let result =
        unsafe { shell_link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32) };
    if result.is_err() {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    if len == 0 {
        return None;
    }
    let target = String::from_utf16_lossy(&buffer[..len]);
    let target_path = PathBuf::from(target.trim());
    if target_path.as_os_str().is_empty() {
        None
    } else {
        Some(target_path)
    }
}

#[cfg(windows)]
fn extract_shortcut_icon_no_overlay(shortcut_path: &std::path::Path) -> Option<Arc<OwnedIcon>> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::{ExtractIconExW, IShellLinkW, ShellLink};
    use windows::Win32::UI::WindowsAndMessaging::HICON;
    use windows::core::{Interface, PCWSTR};

    let shell_link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = shell_link.cast().ok()?;
    let wide_path = to_wide_null(&shortcut_path.to_string_lossy());
    unsafe {
        persist.Load(PCWSTR(wide_path.as_ptr()), STGM_READ).ok()?;
    }

    let mut icon_buf = [0u16; 1024];
    let mut icon_index: i32 = 0;
    if unsafe { shell_link.GetIconLocation(&mut icon_buf, &mut icon_index) }.is_err() {
        return None;
    }
    let len = icon_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(icon_buf.len());
    if len == 0 {
        return None;
    }
    let icon_path = String::from_utf16_lossy(&icon_buf[..len]);
    let wide_icon_path = to_wide_null(icon_path.trim());
    let mut large_icon = HICON::default();
    let extracted = unsafe {
        ExtractIconExW(
            PCWSTR(wide_icon_path.as_ptr()),
            icon_index,
            Some(&mut large_icon),
            None,
            1,
        )
    };
    if extracted == 0 {
        return None;
    }
    OwnedIcon::from_raw(large_icon).map(Arc::new)
}

#[cfg(windows)]
fn extract_file_icon(path: &std::path::Path) -> Option<Arc<OwnedIcon>> {
    use std::mem::size_of;
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    use windows::core::PCWSTR;

    let wide = to_wide_null(&path.to_string_lossy());
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 {
        return None;
    }
    OwnedIcon::from_raw(info.hIcon).map(Arc::new)
}

#[cfg(windows)]
struct EnumWindowsContext {
    current_pid: u32,
    foreground_raw: Option<isize>,
    entries: Vec<NativeTaskbarIcon>,
}

#[cfg(windows)]
fn discover_running_taskbar_windows(foreground_raw: Option<isize>) -> Vec<NativeTaskbarIcon> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
    use windows::core::BOOL;

    unsafe extern "system" fn callback(hwnd: HWND, data: LPARAM) -> BOOL {
        let context = unsafe { &mut *(data.0 as *mut EnumWindowsContext) };
        if let Some(entry) =
            inspect_taskbar_window(hwnd, context.current_pid, context.foreground_raw)
        {
            context.entries.push(entry);
        }
        BOOL(1)
    }

    let mut context = EnumWindowsContext {
        current_pid: unsafe { GetCurrentProcessId() },
        foreground_raw,
        entries: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(callback),
            LPARAM(&mut context as *mut EnumWindowsContext as isize),
        );
    }
    context.entries
}

#[cfg(windows)]
fn inspect_taskbar_window(
    hwnd: windows::Win32::Foundation::HWND,
    current_pid: u32,
    foreground_raw: Option<isize>,
) -> Option<NativeTaskbarIcon> {
    use std::mem::size_of;
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    if !unsafe { IsWindowVisible(hwnd).as_bool() } {
        return None;
    }

    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 || pid == current_pid {
        return None;
    }

    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return None;
    }

    let owner = unsafe { GetWindow(hwnd, GW_OWNER) };
    let has_owner = owner.is_ok_and(|owner_hwnd| !owner_hwnd.is_invalid());
    if has_owner && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return None;
    }

    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut core::ffi::c_void,
            size_of::<u32>() as u32,
        )
    };
    if hr.is_ok() && cloaked != 0 {
        return None;
    }

    let title_len = unsafe { GetWindowTextLengthW(hwnd) };
    if title_len <= 0 {
        return None;
    }
    let mut title_buf = vec![0u16; title_len as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
    if copied <= 0 {
        return None;
    }
    let label = String::from_utf16_lossy(&title_buf[..copied as usize])
        .trim()
        .to_string();
    if label.is_empty() || label == "Program Manager" || label == "Windows Input Experience" {
        return None;
    }

    let executable = process_executable_path(pid);
    let icon = get_window_icon(hwnd).or_else(|| executable.as_deref().and_then(extract_file_icon));
    let hwnd_raw = hwnd.0 as isize;
    Some(NativeTaskbarIcon {
        label,
        executable,
        shortcut_path: None,
        hwnd: Some(hwnd_raw),
        pinned: false,
        running: true,
        active: foreground_raw == Some(hwnd_raw),
        icon,
    })
}

#[cfg(windows)]
fn process_executable_path(pid: u32) -> Option<PathBuf> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if result.is_err() || len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &buffer[..len as usize],
    )))
}

#[cfg(windows)]
fn get_window_icon(hwnd: windows::Win32::Foundation::HWND) -> Option<Arc<OwnedIcon>> {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CopyIcon, GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, HICON, ICON_BIG, ICON_SMALL,
        ICON_SMALL2, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
    };

    let try_copy = |raw: usize| -> Option<Arc<OwnedIcon>> {
        if raw == 0 {
            return None;
        }
        let hicon = HICON(raw as *mut core::ffi::c_void);
        let copied = unsafe { CopyIcon(hicon).ok()? };
        OwnedIcon::from_raw(copied).map(Arc::new)
    };

    for icon_kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let mut result: usize = 0;
        let ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(icon_kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                40,
                Some(&mut result),
            )
        };
        if ok.0 != 0
            && let Some(icon) = try_copy(result)
        {
            return Some(icon);
        }
    }

    for index in [GCLP_HICON, GCLP_HICONSM] {
        let raw = unsafe { GetClassLongPtrW(hwnd, index) };
        if let Some(icon) = try_copy(raw) {
            return Some(icon);
        }
    }
    None
}
