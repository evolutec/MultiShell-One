use ms_core::{
    Capabilities, Element, ElementKind, Id, Profile, Rect, Screen, Snapshot, SurfaceConfig,
    VirtualDesktop, VirtualDesktopSnapshot,
};
use ms_ui::{PreviewDrawCommand, PreviewModel, PreviewVisualKind, SettingsSection};
use std::collections::BTreeMap;

#[test]
fn clicking_taskbar_routes_to_taskbar_settings() {
    let profile = Profile {
        id: Id::from_u128(1),
        name: "Default".into(),
        desktops: vec![VirtualDesktop {
            id: Id::from_u128(2),
            name: "Desktop 1".into(),
            ordinal: 0,
        }],
        screens: vec![Screen {
            id: Id::from_u128(3),
            device_path: "DISPLAY1".into(),
            edid_fingerprint: None,
            name: "Primary".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            work_area: Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            },
            dpi: 96,
            primary: true,
        }],
        elements: vec![Element {
            id: Id::from_u128(4),
            kind: ElementKind::Taskbar {
                style: ms_core::TaskbarStyle::NotchedPill,
            },
            bounds: Rect {
                x: 0,
                y: 1000,
                width: 1920,
                height: 80,
            },
            enabled: true,
            properties: BTreeMap::new(),
        }],
        surfaces: vec![],
    };
    let preview = PreviewModel::default();
    let hit = preview.hit_test(&profile, 50, 1020).expect("taskbar hit");
    assert_eq!(hit.section, SettingsSection::Taskbar);
    let layout = preview.taskbar_layout(&profile, Id::from_u128(2), &profile.screens[0]);
    assert!(layout.notched);
    assert_eq!(layout.visual.width, 1872);
}

#[test]
fn surface_preview_uses_the_selected_desktop_and_screen_configuration() {
    let mut profile = Profile {
        id: Id::from_u128(10),
        name: "Surface profile".into(),
        desktops: vec![VirtualDesktop {
            id: Id::from_u128(20),
            name: "Desktop 1".into(),
            ordinal: 0,
        }],
        screens: vec![Screen {
            id: Id::from_u128(30),
            device_path: "DISPLAY1".into(),
            edid_fingerprint: None,
            name: "Primary".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            work_area: Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            },
            dpi: 96,
            primary: true,
        }],
        elements: vec![],
        surfaces: vec![SurfaceConfig {
            desktop_id: Id::from_u128(20),
            screen_id: Id::from_u128(30),
            elements: vec![Element {
                id: Id::from_u128(40),
                kind: ElementKind::Wallpaper,
                bounds: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1040,
                },
                enabled: true,
                properties: BTreeMap::new(),
            }],
        }],
    };
    let preview = PreviewModel::default();
    let hit = preview
        .hit_test_surface(&profile, Id::from_u128(20), Id::from_u128(30), 100, 100)
        .expect("surface wallpaper hit");
    assert_eq!(hit.section, SettingsSection::Wallpaper);
    profile.surfaces.clear();
    assert!(
        preview
            .hit_test_surface(&profile, Id::from_u128(20), Id::from_u128(30), 100, 100)
            .is_none()
    );
}

#[test]
fn desktop_preview_preserves_two_screen_geometry_and_routes_hits() {
    let desktop_id = Id::from_u128(50);
    let left_id = Id::from_u128(51);
    let right_id = Id::from_u128(52);
    let left = Screen {
        id: left_id,
        device_path: "DISPLAY1".into(),
        edid_fingerprint: None,
        name: "Left".into(),
        bounds: Rect {
            x: -1280,
            y: 80,
            width: 1280,
            height: 1024,
        },
        work_area: Rect {
            x: -1280,
            y: 80,
            width: 1280,
            height: 984,
        },
        dpi: 96,
        primary: false,
    };
    let right = Screen {
        id: right_id,
        device_path: "DISPLAY2".into(),
        edid_fingerprint: None,
        name: "Primary".into(),
        bounds: Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        work_area: Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        },
        dpi: 144,
        primary: true,
    };
    let profile = Profile {
        id: Id::from_u128(53),
        name: "Multi-screen".into(),
        desktops: vec![VirtualDesktop {
            id: desktop_id,
            name: "Desktop 1".into(),
            ordinal: 0,
        }],
        screens: vec![left.clone(), right.clone()],
        elements: vec![],
        surfaces: vec![SurfaceConfig {
            desktop_id,
            screen_id: right_id,
            elements: vec![
                Element {
                    id: Id::from_u128(54),
                    kind: ElementKind::Wallpaper,
                    bounds: Rect {
                        x: 0,
                        y: 0,
                        width: 1920,
                        height: 1040,
                    },
                    enabled: true,
                    properties: BTreeMap::from([("path".into(), "wallpapers/aurora.webp".into())]),
                },
                Element {
                    id: Id::from_u128(55),
                    kind: ElementKind::Taskbar {
                        style: ms_core::TaskbarStyle::NotchedPill,
                    },
                    bounds: Rect {
                        x: 0,
                        y: 1000,
                        width: 1920,
                        height: 80,
                    },
                    enabled: true,
                    properties: BTreeMap::new(),
                },
            ],
        }],
    };
    let snapshot = Snapshot {
        captured_at: "test".into(),
        screens: vec![left, right],
        virtual_desktops: VirtualDesktopSnapshot {
            status: ms_core::SupportStatus::Available,
            desktops: profile.desktops.clone(),
            current_desktop: Some(desktop_id),
            diagnostic: None,
        },
        capabilities: Capabilities {
            monitor_enumeration: true,
            ..Capabilities::default()
        },
        observed_elements: Vec::new(),
        observed_elements_complete: false,
    };
    let mut preview = PreviewModel::default();
    let scene = preview
        .desktop_preview(
            &profile,
            &snapshot,
            desktop_id,
            Rect {
                x: 0,
                y: 0,
                width: 1000,
                height: 400,
            },
        )
        .expect("scene multi-écrans");
    assert_eq!(scene.screens.len(), 2);
    assert!(scene.screens[0].canvas_bounds.x < scene.screens[1].canvas_bounds.x);
    let right_frame = scene.screens[1];
    let hit = preview
        .hit_test_desktop(
            &profile,
            &scene,
            right_frame.canvas_bounds.x + 20,
            right_frame.canvas_bounds.y + 20,
        )
        .expect("hit sur le second écran");
    assert_eq!(hit.element_id, Id::from_u128(54));
    assert_eq!(hit.section, SettingsSection::Wallpaper);
    for kind in [
        PreviewVisualKind::Wallpaper,
        PreviewVisualKind::Start,
        PreviewVisualKind::Apps,
        PreviewVisualKind::Taskbar,
        PreviewVisualKind::Pills,
        PreviewVisualKind::NotificationArea,
        PreviewVisualKind::Widgets,
        PreviewVisualKind::Clock,
    ] {
        assert!(scene.elements.iter().any(|element| element.kind == kind));
    }
    let taskbar = scene
        .elements
        .iter()
        .find(|element| element.kind == PreviewVisualKind::Taskbar && element.screen_id == right_id)
        .cloned()
        .expect("zone taskbar");
    assert_eq!(
        preview
            .hit_test_visual(&scene, taskbar.bounds.x + 2, taskbar.bounds.y + 2)
            .expect("hit visuel taskbar")
            .kind,
        PreviewVisualKind::Taskbar
    );
    assert_eq!(
        taskbar.taskbar_style,
        Some(ms_core::TaskbarStyle::NotchedPill)
    );
    let rendered = preview.render_scene(&profile, &scene);
    assert!(rendered.commands.iter().any(|command| matches!(
        command,
        PreviewDrawCommand::Wallpaper {
            source: Some(source),
            ..
        } if source == "wallpapers/aurora.webp"
    )));
    assert!(rendered.commands.iter().any(|command| matches!(
        command,
        PreviewDrawCommand::Taskbar {
            style: ms_core::TaskbarStyle::NotchedPill,
            ..
        }
    )));
    let navigation = preview
        .activate_visual(&profile, &scene, taskbar.bounds.x + 2, taskbar.bounds.y + 2)
        .expect("ouverture de la configuration taskbar");
    assert_eq!(navigation.section, SettingsSection::Taskbar);
    assert_eq!(navigation.selection.element_id, Some(Id::from_u128(55)));

    let widget = scene
        .elements
        .iter()
        .find(|element| element.kind == PreviewVisualKind::Widgets)
        .expect("zone widget sans élément configuré");
    let mut widget_model = PreviewModel::default();
    widget_model
        .activate_visual(&profile, &scene, widget.bounds.x + 1, widget.bounds.y + 1)
        .expect("sélection de la zone widget");
    let widget_scene = widget_model.render_scene(&profile, &scene);
    let halos: Vec<_> = widget_scene
        .commands
        .iter()
        .filter_map(|command| match command {
            PreviewDrawCommand::SelectionHalo { screen_id, bounds } => Some((*screen_id, *bounds)),
            _ => None,
        })
        .collect();
    assert_eq!(halos, vec![(widget.screen_id, widget.bounds)]);
}
