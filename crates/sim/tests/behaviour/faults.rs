//! Faults are told in words that help.

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{pair, solve};

pub(crate) fn complaint(b: &Board, s: &Setup, study: Study) -> String {
    match solve(b, s, study) {
        Err(Failure::Problems(p)) => p.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" | "),
        other => panic!("{other:?}"),
    }
}

fn told(b: &Board, s: &Setup, study: Study, want: &str) {
    let text = complaint(b, s, study);
    assert!(text.contains(want), "“{text}” does not say “{want}”");
}

#[test]
fn copper_needs_a_thickness() {
    let (b, s) = pair();
    let mut bare = b.clone();
    bare.stackup = Default::default();
    told(&bare, &s, Study::Both, "no physical stackup");
    let mut flat = b.clone();
    std::sync::Arc::make_mut(&mut flat.stackup)[0].thickness = 0;
    told(&flat, &s, Study::Power, "The copper on F.Cu has no thickness");
}

#[test]
fn a_load_needs_a_source_a_part_and_a_way_back() {
    let (b, s) = pair();
    let mut none = s.clone();
    none.sources.clear();
    told(&b, &none, Study::Power, "There is no source");
    let mut other = s.clone();
    other.loads[0].from.part = "U9".into();
    told(&b, &other, Study::Power, "no part called U9");

    let mut open = s.clone();
    open.loads[0].to = None;
    told(&b, &open, Study::Power, "does not say where its current returns");
}

#[test]
fn a_load_on_an_island_has_no_source() {
    let (b, s) = pair();
    // An island: its load has nothing to feed it.
    let mut cut = b.clone();
    copper(&mut cut, A, F, vec![slab(50.0, 0.0, 60.0, 1.0)]);
    add(
        &mut cut,
        part(
            "U5",
            Point::ZERO,
            vec![smd("1", Point::mm(55.0, 0.5), PadShape::Rect, 0.5, 0.5, A, F)],
        ),
    );
    let mut lost = s.clone();
    lost.loads[0].from = pins("U5", "1", "A");
    told(
        &cut,
        &lost,
        Study::Power,
        "Chip on A is not joined to any source by copper",
    );
}

#[test]
fn a_hole_too_small_to_make_needs_a_size() {
    let (b, s) = pair();
    let mut tiny = b.clone();
    via(&mut tiny, A, Point::mm(20.0, 0.5), 0.6, 0.00001);
    told(&tiny, &s, Study::Power, "cannot be made");
    // With a size for it, it is the same as a board that has that size.
    let mut sized = s.clone();
    sized.copper.unset_hole_mm = Some(0.3);
    let mut real = b.clone();
    via(&mut real, A, Point::mm(20.0, 0.5), 0.6, 0.3);
    let volts = |b: &Board, s: &Setup| solve(b, s, Study::Power).unwrap().power.unwrap().loads[0].volts;
    assert_eq!(volts(&tiny, &sized), volts(&real, &s));
}

#[test]
fn a_zone_must_be_filled() {
    let (b, s) = pair();
    let mut empty = b.clone();
    let zone = Zone {
        name: None,
        net: GND,
        layers: [F].into_iter().collect(),
        outline: vec![slab(0.0, 0.0, 5.0, 5.0)],
        fills: vec![],
        priority: 0,
        clearance: 0,
        min_width: 0,
        join: PadJoin::Spokes,
        spoke_gap: 0,
        spoke_width: 0,
        pour: Default::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
    };
    std::sync::Arc::make_mut(&mut empty.zones).push(zone.into());
    told(&empty, &s, Study::Power, "has never been filled");
}

#[test]
fn heat_needs_a_power_and_a_closed_outline() {
    let (b, s) = pair();
    told(&b, &s, Study::Heat, "Nothing gives off heat");
    let mut open = b.clone();
    std::sync::Arc::make_mut(&mut open.shapes).retain(|s| s.net != NetId::NONE);
    told(&open, &s, Study::Both, "has no outline");
    let mut gap = b.clone();
    let shapes = std::sync::Arc::make_mut(&mut gap.shapes);
    let first = shapes.iter().position(|s| s.net == NetId::NONE).unwrap();
    shapes.remove(first);
    told(&gap, &s, Study::Both, "The board outline is open");
}
