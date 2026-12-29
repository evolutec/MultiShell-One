use ms_platform_windows::{PlatformSnapshotProvider, WindowsSnapshotProvider};

fn main() {
    let provider = WindowsSnapshotProvider;
    match provider.snapshot() {
        Ok(snapshot) => println!(
            "MultiShell-One: {} écran(s) découvert(s)",
            snapshot.screens.len()
        ),
        Err(error) => println!("MultiShell-One: découverte indisponible: {error}"),
    }
}
