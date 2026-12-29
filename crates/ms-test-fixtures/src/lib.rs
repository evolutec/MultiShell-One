//! Fixtures stables pour tester le domaine et le preview sans Windows réel.

use ms_core::{Capabilities, Id, Profile, Rect, Screen, Snapshot, VirtualDesktop};

pub fn primary_screen() -> Screen {
    Screen {
        id: Id::from_u128(10),
        device_path: "fixture://DISPLAY1".into(),
        edid_fingerprint: Some("fixture-edid-1".into()),
        name: "Fixture Primary".into(),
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
    }
}

pub fn minimal_profile() -> Profile {
    Profile {
        id: Id::from_u128(1),
        name: "Fixture Default".into(),
        desktops: vec![VirtualDesktop {
            id: Id::from_u128(2),
            name: "Desktop 1".into(),
            ordinal: 0,
        }],
        screens: vec![primary_screen()],
        elements: vec![],
    }
}

pub fn empty_snapshot() -> Snapshot {
    Snapshot {
        captured_at: "fixture".into(),
        screens: vec![primary_screen()],
        capabilities: Capabilities::default(),
    }
}
