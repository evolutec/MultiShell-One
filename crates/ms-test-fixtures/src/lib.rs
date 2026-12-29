//! Fixtures stables pour tester le domaine et le preview sans Windows réel.

use ms_core::{
    Capabilities, Id, Profile, Rect, Screen, Snapshot, VirtualDesktop, VirtualDesktopSnapshot,
};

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
        surfaces: vec![],
    }
}

pub fn empty_snapshot() -> Snapshot {
    Snapshot {
        captured_at: "fixture".into(),
        screens: vec![primary_screen()],
        virtual_desktops: VirtualDesktopSnapshot::unsupported(),
        capabilities: Capabilities::default(),
        observed_elements: Vec::new(),
        observed_elements_complete: false,
    }
}

pub fn secondary_screen() -> Screen {
    Screen {
        id: Id::from_u128(11),
        device_path: "fixture://DISPLAY2".into(),
        edid_fingerprint: Some("fixture-edid-2".into()),
        name: "Fixture Portrait".into(),
        bounds: Rect {
            x: -1200,
            y: 0,
            width: 1200,
            height: 1920,
        },
        work_area: Rect {
            x: -1200,
            y: 0,
            width: 1200,
            height: 1880,
        },
        dpi: 144,
        primary: false,
    }
}

pub fn multi_screen_snapshot() -> Snapshot {
    Snapshot {
        captured_at: "fixture-multi-screen".into(),
        screens: vec![primary_screen(), secondary_screen()],
        virtual_desktops: VirtualDesktopSnapshot {
            status: ms_core::SupportStatus::Available,
            desktops: vec![VirtualDesktop {
                id: Id::from_u128(20),
                name: "Desktop 1".into(),
                ordinal: 0,
            }],
            current_desktop: Some(Id::from_u128(20)),
            diagnostic: None,
        },
        capabilities: Capabilities {
            monitor_enumeration: true,
            screen_dpi: true,
            virtual_desktops: true,
            current_virtual_desktop: true,
            dwm_thumbnails: true,
            ..Capabilities::default()
        },
        observed_elements: Vec::new(),
        observed_elements_complete: false,
    }
}
