use ms_platform_windows::{PlatformSnapshotProvider, WindowsSnapshotProvider};

use multi_shell_one::SettingsStore;

fn main() {
    let provider = WindowsSnapshotProvider;
    match provider.snapshot() {
        Ok(snapshot) => println!(
            "MultiShell-One: {} écran(s) découvert(s)",
            snapshot.screens.len()
        ),
        Err(error) => println!("MultiShell-One: découverte indisponible: {error}"),
    }

    let settings_path = std::env::var_os("MULTISHELL_ONE_SETTINGS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("settings.json"));
    let store = SettingsStore::new(settings_path);
    println!(
        "MultiShell-One: stockage configuré dans {}",
        store.path().display()
    );
}
