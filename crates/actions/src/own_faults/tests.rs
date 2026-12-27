//! What a footprint breaks by itself, and which others do not.

use ecad_edit::MAKER_LIMITS;
use ecad_model::{mm, *};
use ecad_parts::{FootprintEntry, FootprintLibrary, Index, Libraries, Search};

use super::*;

/// Pads of 0.3 mm by 1 mm and 0.45 mm apart, two of them for one pin, and a hole in the last, which is 0.2 mm in what is
/// called fine.
fn footprint(library: &str) -> Footprint {
    let hole = if library.contains("Fine") { 200_000 } else { 400_000 };
    let pad = |(n, number): (i64, &str)| Pad {
        number: number.into(),
        shape: PadShape::Rect,
        at: Point::new(n * 450_000, 0),
        size: (300_000, mm(1.0)),
        layers: [LayerId(0)].into_iter().collect(),
        ..Pad::default()
    };
    let mut pads: Vec<Pad> = [(0, "1"), (1, "2"), (2, "3"), (3, "3")].map(pad).into();
    pads.push(Pad {
        kind: PadKind::Through,
        at: Point::new(0, mm(5.0)),
        size: (hole + 400_000, hole + 400_000),
        drill: Some((hole, hole)),
        layers: [LayerId(0), LayerId(1)].into_iter().collect(),
        ..pad((0, "9"))
    });
    Footprint {
        library: library.into(),
        pads,
        ..Footprint::default()
    }
}

fn read(library: &str) -> LibraryFootprint {
    LibraryFootprint {
        footprint: footprint(library),
        details: FootprintDetails::default(),
        pads: Default::default(),
        free_texts: Default::default(),
        text: "".into(),
    }
}

/// A library of each name, with the footprints that can be had.
fn libraries() -> Libraries {
    let entry = |(name, pads): (&str, &str)| FootprintEntry {
        name: name.into(),
        pads: pads.into(),
        ..FootprintEntry::default()
    };
    let all = [
        ("Plug_C_Fine", "1 2 3 9"),
        ("Plug_C_Wide", "9 1 2 3"),
        ("Plug_C_Fine2", "1 2 3 9"),
        ("Plug_C_More", "1 2 3 4 9"),
        ("Jack_C_Wide", "1 2 3 9"),
    ];
    let library = |name: &str| FootprintLibrary {
        name: name.into(),
        path: Default::default(),
        footprints: Arc::new(all.into_iter().map(entry).collect()),
    };
    let index = Index {
        footprints: ["Connector_Test", "Sensors"].map(library).into(),
        ..Index::default()
    };
    let find = |_: &Arc<Vec<Layer>>, names: &[Arc<str>]| LibraryFootprints {
        by_name: names
            .iter()
            .map(|name| (name.clone(), Ok(Arc::new(read(name)))))
            .collect(),
        unread: vec![],
    };
    Libraries::new(move || Arc::new(Search::new(Arc::new(index))), find)
}

fn told(library: &str, clearance: Nm, limits: Limits) -> Vec<String> {
    let layer = |name: &str| Layer {
        name: name.into(),
        title: None,
        kind: LayerKind::Copper(CopperUse::Signal),
        side: Side::Inner,
    };
    let class = NetClass {
        name: "Default".into(),
        clearance: Some(clearance),
        ..NetClass::default()
    };
    let board = Board {
        layers: Arc::new(vec![layer("F.Cu"), layer("B.Cu")]),
        classes: Arc::new(vec![class]),
        limits: Arc::new(limits),
        ..Board::default()
    };
    let found = LibraryFootprints {
        by_name: [(library.into(), Ok(Arc::new(read(library))))].into(),
        unread: vec![],
    };
    let rules = Rules::new(&board, &DesignSettings::default(), crate::strokes_of);
    let parts = ["U1", "U2"].map(|name| (name, library.into()));
    of_libraries(&rules, &board, &libraries(), &found, parts)
}

#[test]
fn a_new_footprint_is_held_against_the_limits_alone() {
    let usual = told("Sensors:Plug_C_Fine", mm(0.2), Limits::default());
    assert_eq!(
        usual,
        [
            "U1, U2: footprint Sensors:Plug_C_Fine breaks limits by itself: clearance 0.15 mm at 1 and 2, 0.2 mm \
             needed, 2 places; hole 0.2 mm at 9, 0.3 mm needed. Take another footprint, or a maker that builds it, \
             with a class clearance to match. Otherwise tell the user."
        ]
    );
    let jlcpcb = MAKER_LIMITS.iter().find(|one| one.name == "JLCPCB").unwrap();
    assert_eq!(
        told("Sensors:Plug_C_Fine", mm(0.1), jlcpcb.limits()),
        [""; 0],
        "0.15 mm is what it needs between pads"
    );
    let mut closer = jlcpcb.limits();
    closer.hole = Some(250_000);
    assert!(told("Sensors:Plug_C_Fine", mm(0.1), closer)[0].contains("itself: hole 0.2 mm"));
}

#[test]
fn connectors_that_keep_the_limits_are_named_for_one_that_does_not() {
    let said = &told("Connector_Test:Plug_C_Fine", mm(0.1), Limits::default())[0];
    let end = "These connectors have the same pins and keep the limits: Connector_Test:Plug_C_Wide. Take one, and its \
               name as the value.";
    assert!(said.ends_with(end), "{said}");
}
