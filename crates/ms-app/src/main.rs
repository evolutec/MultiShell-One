use ms_platform_windows::{PlatformSnapshotProvider, WindowsSnapshotProvider};

use multi_shell_one::EmbeddedStateStore;

fn main() {
    let provider = WindowsSnapshotProvider;
    match provider.snapshot() {
        Ok(snapshot) => println!(
            "MultiShell-One: {} écran(s) découvert(s)",
            snapshot.screens.len()
        ),
        Err(error) => println!("MultiShell-One: découverte indisponible: {error}"),
    }

    let state_path = std::env::var_os("MULTISHELL_ONE_STATE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("multishell-one.redb"));
    let store = EmbeddedStateStore::new(state_path);
    println!(
        "MultiShell-One: stockage redb configuré dans {}",
        store.path().display()
    );
}
