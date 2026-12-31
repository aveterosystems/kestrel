use std::{
    fs,
    path::{Path, PathBuf},
};

use ecad_render::SymbolStyle;

use crate::{
    drawings::{
        schematic::Signs,
        seeing::{Seeing, Style},
        shows::OtherLayers,
    },
    keys::KeySet,
    layout::Panel,
    panels::browse::Kept,
    settings::{BoardView, Pointing, RECENT, Scrolling, Settings, unit::Unit},
};

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ecad-app-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

#[test]
fn settings_come_back_as_they_were_saved() {
    let file = folder("round").join("deep/settings.json");
    let mut s = Settings {
        unit: Unit::Mil,
        kicad_letters: true,
        symbol_grid: 635_000,
        other_layers: OtherLayers::Hide,
        dimmed: 0.5,
        exact_shapes: true,
        seeing: Seeing {
            through: true,
            net_style: Style::Outline,
            ..Default::default()
        },
        pointing: Pointing {
            wheel: Scrolling::Moves,
            reversed: true,
            ..Default::default()
        },
        look_for_releases: false,
        symbol_style: SymbolStyle::American,
        signs: Signs {
            power: false,
            ..Default::default()
        },
        key_set: KeySet::Orcad,
        wire_gap: None,
        ..Default::default()
    };
    s.layout.move_to(Panel::Browse, crate::layout::Side::Right, 0);
    s.layouts.insert("Mine é".into(), s.layout.clone());
    s.keys.insert("route".into(), "X|P T".into());
    s.looks.dark_layers.insert(2, 0x123456);
    s.looks.dark_board.insert(crate::theme::BoardColour::ViaHoles, 0x654321);
    s.looks.light_ready = "Dark board".into();
    s.window = Some([1., 2., 900., 700.]);
    let view = BoardView {
        layer: 3,
        seen: vec![true, false],
        others: OtherLayers::Hide,
        extras: vec!["silk".into()],
        strength: [0.5; 5],
        flipped: true,
    };
    s.views.insert("Power".into(), view);
    s.opened(Path::new("/a b/board.kicad_pcb"));
    let kept = Kept {
        nets: true,
        open: [("bus DIG".to_owned(), true)].into(),
    };
    s.browse.insert("/a b/board.kicad_pcb".into(), kept);
    s.part_names
        .insert("/a b/board.kicad_pcb".into(), [("one".to_owned(), false)].into());
    s.export.zip = true;
    s.export.drawings.insert("F.Fab".into());
    s.save(&file).expect("a temporary folder can be written");
    assert_eq!(Settings::load(&file), (s, None));
}

#[test]
fn a_damaged_file_is_kept_and_the_app_still_starts() {
    let dir = folder("bad");
    fs::create_dir_all(&dir).expect("a temporary folder");
    for bad in [&b"{\"layout\": {"[..], b"", b"\xff\xfe\0", b"[1,2]", b"null"] {
        let file = dir.join("settings.json");
        fs::write(&file, bad).expect("a temporary file");
        let (s, note) = Settings::load(&file);
        assert_eq!(s, Settings::default());
        assert!(note.is_some());
        assert_eq!(fs::read(dir.join("settings.damaged.json")).ok().as_deref(), Some(bad));
    }
    assert_eq!(Settings::load(&dir.join("none.json")), (Settings::default(), None));
}

#[test]
fn one_bad_value_costs_only_itself() {
    let s = Settings::read(&serde_json::json!({
        "unit": "furlong", "grids": {"step": 0}, "symbol_grid": 7, "dimmed": -3, "pointing": {"wheel": "spins"}, "kicad_letters": "all", "symbol_style": "martian", "key_set": "kicad", "keys": 4, "recent": ["/x", 9], "from_the_future": {}
    }));
    assert_eq!((s.unit, s.key_set), (Unit::Mm, KeySet::Kicad));
    assert!(!s.kicad_letters);
    assert_eq!(
        (&s.grids, s.symbol_grid, s.dimmed),
        (&crate::grids::Grids::default(), 1_270_000, 0.05)
    );
    assert_eq!(s.pointing, Pointing::default());
    assert_eq!(s.symbol_style, SymbolStyle::AsDrawn);
    assert_eq!(s.recent, [PathBuf::from("/x")]);
}

#[test]
fn recent_files_are_newest_first_without_repeats() {
    let mut s = Settings::default();
    for i in 0..14 {
        s.opened(Path::new(&format!("/{}", i % 12)));
    }
    assert_eq!(s.recent.len(), RECENT);
    assert_eq!(s.recent[0], Path::new("/1"));
    assert_eq!(s.recent.iter().filter(|p| **p == *Path::new("/1")).count(), 1);
}

#[test]
fn lengths_read_in_both_units() {
    assert_eq!(Unit::Mm.full(250_000., 3), "0.250 mm");
    assert_eq!(Unit::Mil.show(254_000., 3), "10.0");
    assert_eq!(Unit::Mil.show(23_350_000., 2), "919");
}

#[test]
fn nothing_never_reads_as_minus_nothing() {
    assert_eq!(Unit::Mm.full(-0., 2), "0.00 mm");
    assert_eq!(Unit::Mm.show(-4_000., 2), "0.00");
    assert_eq!(Unit::Mil.show(-100., 2), "0");
    assert_eq!(Unit::Mm.show(-10_000., 2), "-0.01");
}
