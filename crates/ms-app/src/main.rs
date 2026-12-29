#[cfg(windows)]
fn main() {
    if let Err(error) = run() {
        eprintln!("MultiShell-One: échec du démarrage: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn build_detached_screen_zones(
    screen: &ms_core::Screen,
    icon_count: usize,
) -> (
    (
        ms_platform_windows::TaskbarLayout,
        Vec<ms_platform_windows::TaskbarLayer>,
    ),
    (
        ms_platform_windows::TaskbarLayout,
        Vec<ms_platform_windows::TaskbarLayer>,
    ),
    (
        ms_platform_windows::TaskbarLayout,
        Vec<ms_platform_windows::TaskbarLayer>,
    ),
    (
        ms_platform_windows::TaskbarLayout,
        Vec<ms_platform_windows::TaskbarLayer>,
    ),
) {
    use ms_core::Rect;
    use ms_platform_windows::{TaskbarLayer, TaskbarLayerKind, TaskbarLayout};

    let height = 48u32;
    let margin = 12i32;
    let gap = 10i32;
    let y = screen.work_area.y + screen.work_area.height as i32 - height as i32 - 4;
    let pad = 5i32;
    let inner_height = height.saturating_sub(10).max(1);

    let make_zone = |x: i32, width: u32, kind: TaskbarLayerKind| {
        let visual = Rect {
            x,
            y,
            width,
            height,
        };
        let layout = TaskbarLayout {
            reservation: visual,
            visual,
            corner_radius: 14,
            notched: false,
        };
        let layer = TaskbarLayer {
            kind,
            bounds: Rect {
                x: x + pad,
                y: y + pad,
                width: width.saturating_sub(10).max(1),
                height: inner_height,
            },
        };
        (layout, vec![layer])
    };

    // Zones détachées : Start (gauche), Pills + Tray (droite).
    let start_zone = make_zone(screen.work_area.x + margin, 56, TaskbarLayerKind::Start);
    let tray_width = 116u32;
    let tray_x = screen.work_area.x + screen.work_area.width as i32 - margin - tray_width as i32;
    let tray_zone = make_zone(tray_x, tray_width, TaskbarLayerKind::NotificationArea);
    let pills_width = 96u32;
    let pills_x = tray_x - gap - pills_width as i32;
    let pills_zone = make_zone(pills_x, pills_width, TaskbarLayerKind::Pill);

    // Taskbar principale raccourcie et centrée : uniquement Config + icônes natives.
    let icons_width = (icon_count.max(1) as u32) * 44;
    let config_width = 88u32;
    let min_x = start_zone.0.visual.x + start_zone.0.visual.width as i32 + gap;
    let max_x = pills_x - gap;
    let max_taskbar_width = (max_x - min_x).max(160) as u32;
    let desired_width = 12 + config_width + 8 + icons_width + 12;
    let taskbar_width = desired_width.clamp(180, max_taskbar_width);
    let taskbar_x = screen.work_area.x
        + ((screen.work_area.width as i32 - taskbar_width as i32) / 2)
            .max(start_zone.0.visual.width as i32 + margin + gap);
    let taskbar_x = taskbar_x.min(max_x - taskbar_width as i32).max(min_x);
    let taskbar_visual = Rect {
        x: taskbar_x,
        y,
        width: taskbar_width,
        height,
    };
    let taskbar_layout = TaskbarLayout {
        reservation: taskbar_visual,
        visual: taskbar_visual,
        corner_radius: 14,
        notched: false,
    };
    let taskbar_layers = vec![
        TaskbarLayer {
            kind: TaskbarLayerKind::Customization,
            bounds: Rect {
                x: taskbar_x + 12,
                y: y + pad,
                width: config_width,
                height: inner_height,
            },
        },
        TaskbarLayer {
            kind: TaskbarLayerKind::PinnedApp,
            bounds: Rect {
                x: taskbar_x + 12 + config_width as i32 + 8,
                y: y + pad,
                width: icons_width,
                height: inner_height,
            },
        },
    ];

    (
        (taskbar_layout, taskbar_layers),
        start_zone,
        pills_zone,
        tray_zone,
    )
}

#[cfg(windows)]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use ms_core::TaskbarStyle;
    use ms_platform_windows::{
        AppBarWindowEvent, AppBarWindowHost, PlatformSnapshotProvider, WindowsSnapshotProvider,
        activate_or_launch_taskbar_icon, discover_native_taskbar_icons, taskbar_icon_signature,
    };
    use ms_renderer_windows::SettingsPreviewController;
    use multi_shell_one::EmbeddedStateStore;
    use std::time::{Duration, Instant};

    let provider = WindowsSnapshotProvider;
    let snapshot = provider.snapshot()?;
    if snapshot.screens.is_empty() {
        return Err("aucun écran détecté pour afficher la taskbar".into());
    }

    if !snapshot.capabilities.virtual_desktops {
        if let Some(diagnostic) = &snapshot.virtual_desktops.diagnostic {
            eprintln!("MultiShell-One: bureaux virtuels indisponibles: {diagnostic}");
        }
    } else {
        println!(
            "MultiShell-One: {} bureau(x) virtuel(s) détecté(s): {}",
            snapshot.virtual_desktops.desktops.len(),
            snapshot
                .virtual_desktops
                .desktops
                .iter()
                .map(|desktop| desktop.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let (profile, active_desktop_id) = runtime_profile(&snapshot);
    let mut native_icons = discover_native_taskbar_icons();
    let mut last_icon_signature = taskbar_icon_signature(&native_icons);
    let pinned_count = native_icons.iter().filter(|icon| icon.pinned).count();
    let running_count = native_icons.iter().filter(|icon| icon.running).count();
    println!(
        "MultiShell-One: {} icône(s) taskbar native(s) détectée(s) ({} épinglée(s), {} active(s))",
        native_icons.len(),
        pinned_count,
        running_count
    );

    let mut screen_hosts = Vec::with_capacity(snapshot.screens.len());
    for screen in &snapshot.screens {
        let (taskbar, start, pills, tray) = build_detached_screen_zones(screen, native_icons.len());

        let mut taskbar_host = AppBarWindowHost::create()?;
        taskbar_host.render_visual_rect(taskbar.0.visual)?;
        taskbar_host.render_taskbar_layers_with_icons(
            TaskbarStyle::Dock,
            taskbar.0,
            taskbar.1,
            native_icons.clone(),
        )?;

        let mut start_host = AppBarWindowHost::create()?;
        start_host.render_visual_rect(start.0.visual)?;
        start_host.render_taskbar_layers(TaskbarStyle::Dock, start.0, start.1)?;

        let mut pills_host = AppBarWindowHost::create()?;
        pills_host.render_visual_rect(pills.0.visual)?;
        pills_host.render_taskbar_layers(TaskbarStyle::Dock, pills.0, pills.1)?;

        let mut tray_host = AppBarWindowHost::create()?;
        tray_host.render_visual_rect(tray.0.visual)?;
        tray_host.render_taskbar_layers(TaskbarStyle::Dock, tray.0, tray.1)?;

        println!(
            "MultiShell-One: zones détachées lancées sur {} (Start, Taskbar, Pills, Tray)",
            screen.name
        );
        screen_hosts.push((
            screen.clone(),
            taskbar_host,
            start_host,
            pills_host,
            tray_host,
        ));
    }

    let state_path = std::env::var_os("MULTISHELL_ONE_STATE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("multishell-one.redb"));
    let store = EmbeddedStateStore::new(state_path);
    println!(
        "MultiShell-One: stockage redb configuré dans {}",
        store.path().display()
    );

    let mut customization_panel: Option<SettingsPreviewController> = None;
    let mut last_icon_refresh = Instant::now();
    loop {
        for (screen, taskbar_host, start_host, pills_host, tray_host) in &mut screen_hosts {
            let mut events = taskbar_host.pump_pending_messages();
            events.extend(start_host.pump_pending_messages());
            events.extend(pills_host.pump_pending_messages());
            events.extend(tray_host.pump_pending_messages());
            for event in events {
                match event {
                    AppBarWindowEvent::CustomizationRequested => {
                        open_customization_panel(
                            &mut customization_panel,
                            &profile,
                            &snapshot,
                            active_desktop_id,
                        )?;
                    }
                    AppBarWindowEvent::StartRequested => {
                        println!("MultiShell-One: zone Start cliquée sur {}", screen.name);
                    }
                    AppBarWindowEvent::PillsRequested => {
                        println!("MultiShell-One: zone Pills cliquée sur {}", screen.name);
                    }
                    AppBarWindowEvent::NotificationAreaRequested => {
                        println!("MultiShell-One: zone Tray cliquée sur {}", screen.name);
                    }
                    AppBarWindowEvent::NativeIconRequested(index) => {
                        if let Some(entry) = native_icons.get(index) {
                            if let Err(error) = activate_or_launch_taskbar_icon(entry) {
                                eprintln!(
                                    "MultiShell-One: impossible d'activer '{}': {error}",
                                    entry.label
                                );
                            }
                        }
                    }
                    AppBarWindowEvent::PositionChanged
                    | AppBarWindowEvent::DisplayChanged
                    | AppBarWindowEvent::WorkAreaChanged => {
                        let (taskbar, start, pills, tray) =
                            build_detached_screen_zones(screen, native_icons.len());
                        taskbar_host.render_visual_rect(taskbar.0.visual)?;
                        taskbar_host.render_taskbar_layers_with_icons(
                            TaskbarStyle::Dock,
                            taskbar.0,
                            taskbar.1,
                            native_icons.clone(),
                        )?;
                        start_host.render_visual_rect(start.0.visual)?;
                        start_host.render_taskbar_layers(TaskbarStyle::Dock, start.0, start.1)?;
                        pills_host.render_visual_rect(pills.0.visual)?;
                        pills_host.render_taskbar_layers(TaskbarStyle::Dock, pills.0, pills.1)?;
                        tray_host.render_visual_rect(tray.0.visual)?;
                        tray_host.render_taskbar_layers(TaskbarStyle::Dock, tray.0, tray.1)?;
                    }
                    _ => {}
                }
            }
        }
        if last_icon_refresh.elapsed() >= Duration::from_millis(500) {
            last_icon_refresh = Instant::now();
            let refreshed = discover_native_taskbar_icons();
            let signature = taskbar_icon_signature(&refreshed);
            if signature != last_icon_signature {
                native_icons = refreshed;
                last_icon_signature = signature;
                for (screen, taskbar_host, _, _, _) in &mut screen_hosts {
                    let (taskbar, _, _, _) =
                        build_detached_screen_zones(screen, native_icons.len());
                    taskbar_host.render_visual_rect(taskbar.0.visual)?;
                    taskbar_host.render_taskbar_layers_with_icons(
                        TaskbarStyle::Dock,
                        taskbar.0,
                        taskbar.1,
                        native_icons.clone(),
                    )?;
                }
            }
        }
        if let Some(panel) = customization_panel.as_mut() {
            if !panel.pump_messages()? {
                customization_panel = None;
            } else {
                while let Some(navigation) = panel.take_navigation() {
                    println!(
                        "MultiShell-One: preview sélectionné: {:?}",
                        navigation.section
                    );
                }
                if let Some(path) = panel.take_apply_wallpaper() {
                    match ms_platform_windows::apply_wallpaper(&path) {
                        Ok(()) => println!("MultiShell-One: fond d'écran appliqué: {path}"),
                        Err(error) => {
                            eprintln!("MultiShell-One: impossible d'appliquer le fond d'écran: {error}")
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}

#[cfg(windows)]
fn runtime_profile(snapshot: &ms_core::Snapshot) -> (ms_core::Profile, ms_core::Id) {
    use ms_core::{Element, ElementKind, Id, Profile, SurfaceConfig, TaskbarStyle, VirtualDesktop};
    use std::collections::BTreeMap;

    let desktops = if snapshot.virtual_desktops.desktops.is_empty() {
        vec![VirtualDesktop {
            id: Id::from_u128(0x4d534f0000000001),
            name: "Bureau actuel".into(),
            ordinal: 0,
        }]
    } else {
        snapshot.virtual_desktops.desktops.clone()
    };
    let active_desktop_id = snapshot
        .virtual_desktops
        .current_desktop
        .filter(|id| desktops.iter().any(|desktop| desktop.id == *id))
        .or_else(|| desktops.first().map(|desktop| desktop.id))
        .expect("runtime profile always has a desktop");

    let mut next_element_id = 0x4d534f0000000100u128;
    let mut surfaces = Vec::with_capacity(desktops.len() * snapshot.screens.len());
    for desktop in &desktops {
        for screen in &snapshot.screens {
            let kinds = [
                ElementKind::Wallpaper,
                ElementKind::Taskbar {
                    style: TaskbarStyle::FullWidth,
                },
                ElementKind::StartPanel,
                ElementKind::PluginApp,
                ElementKind::Pills,
                ElementKind::NotificationArea,
            ];
            let elements = kinds
                .into_iter()
                .map(|kind| {
                    let element = Element {
                        id: Id::from_u128(next_element_id),
                        kind,
                        bounds: screen.bounds,
                        enabled: true,
                        properties: BTreeMap::new(),
                    };
                    next_element_id += 1;
                    element
                })
                .collect();
            surfaces.push(SurfaceConfig {
                desktop_id: desktop.id,
                screen_id: screen.id,
                elements,
            });
        }
    }
    (
        Profile {
            id: Id::from_u128(0x4d534f0000000000),
            name: "Runtime".into(),
            desktops,
            screens: snapshot.screens.clone(),
            elements: Vec::new(),
            surfaces,
        },
        active_desktop_id,
    )
}

#[cfg(windows)]
fn open_customization_panel(
    panel: &mut Option<ms_renderer_windows::SettingsPreviewController>,
    profile: &ms_core::Profile,
    snapshot: &ms_core::Snapshot,
    desktop_id: ms_core::Id,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(panel) = panel.as_ref() {
        ms_platform_windows::toggle_window_minimize_restore(panel.window().hwnd().0 as isize);
        return Ok(());
    }

    const PANEL_WIDTH: u32 = 1440;
    const PANEL_HEIGHT: u32 = 900;
    let screen = profile
        .screens
        .iter()
        .find(|screen| screen.primary)
        .or_else(|| profile.screens.first())
        .ok_or("aucun écran disponible pour le panneau de personnalisation")?;
    let panel_controller = ms_renderer_windows::SettingsPreviewController::create(
        profile.clone(),
        snapshot.clone(),
        desktop_id,
        PANEL_WIDTH,
        PANEL_HEIGHT,
    )?;
    panel_controller.window().set_position(
        screen.bounds.x + (screen.bounds.width as i32 - PANEL_WIDTH as i32) / 2,
        screen.bounds.y + (screen.bounds.height as i32 - PANEL_HEIGHT as i32) / 2,
        PANEL_WIDTH,
        PANEL_HEIGHT,
    );
    panel_controller.show();
    *panel = Some(panel_controller);
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("MultiShell-One: l’application taskbar n’est disponible que sur Windows.");
    std::process::exit(1);
}
