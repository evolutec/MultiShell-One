use ms_core::{Element, ElementKind, Id, Profile, Rect, Screen, VirtualDesktop};
use ms_ui::{PreviewModel, SettingsSection};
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
    };
    let preview = PreviewModel::default();
    let hit = preview.hit_test(&profile, 50, 1020).expect("taskbar hit");
    assert_eq!(hit.section, SettingsSection::Taskbar);
}
