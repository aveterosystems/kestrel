//! Whether the pins of placed symbols lie on the things they join.

use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

use ecad_kicad::load_schematic;
use ecad_model::*;

use crate::all_sheets;
use crate::common::each;

#[test]
#[ignore = "needs the corpus"]
fn pins_of_turned_and_mirrored_symbols_meet_their_wires() {
    // By turn and mirror: pins, those that meet something with each order, and symbols.
    let found = Mutex::new(BTreeMap::<(i64, String), [usize; 4]>::new());
    each(&all_sheets(), |path| {
        let Ok(l) = load_schematic(path) else { return };
        // The sheets below have their own turn.
        let sheet = &l.schematic.sheets[0];
        let mut ends: HashSet<Point> = sheet.wires.iter().flat_map(|w| [w.start, w.end]).collect();
        ends.extend(sheet.labels.iter().map(|l| l.at));
        ends.extend(sheet.junctions.iter().map(|j| j.at));
        ends.extend(sheet.no_connects.iter());
        ends.extend(sheet.children.iter().flat_map(|c| c.pins.iter().map(|p| p.at)));
        for s in sheet.symbols.iter() {
            let mut one = [0, 0, 0, 1];
            for p in pins(sheet, s) {
                one[0] += 1;
                one[1] += ends.contains(&put(s, p.at, false)) as usize;
                one[2] += ends.contains(&put(s, p.at, true)) as usize;
                assert_eq!(s.apply(p.at), put(s, p.at, true));
            }
            let mut found = found.lock().unwrap();
            let sum = found
                .entry((s.place.angle as i64, format!("{:?}", s.mirror)))
                .or_default();
            (0..4).for_each(|n| sum[n] += one[n]);
        }
    });
    for ((angle, mirror), [all, mirrored_first, turned_first, symbols]) in found.into_inner().unwrap() {
        println!(
            "{angle:3} {mirror:4}: {symbols} symbols, {all} pins, mirrored first {mirrored_first}, turned first {turned_first}"
        );
        assert!(turned_first >= mirrored_first);
        assert!(turned_first * 10 > all * 8, "too few pins meet anything");
    }
}

/// Where a pin of a symbol is on the sheet, by one of two orders of turning and mirroring.
fn put(s: &Symbol, p: Point, turn_first: bool) -> Point {
    let flip = |p: Point| match s.mirror {
        Mirror::None => p,
        Mirror::X => Point::new(p.x, -p.y),
        Mirror::Y => Point::new(-p.x, p.y),
    };
    let p = if turn_first {
        flip(p.rotated(s.place.angle))
    } else {
        flip(p).rotated(s.place.angle)
    };
    p + s.place.at
}

/// The pins of the unit and body that a symbol shows.
pub fn pins<'a>(sheet: &'a Sheet, s: &Symbol) -> impl Iterator<Item = &'a PinDef> {
    let def = s.def.map(|n| &sheet.library[n]);
    let (unit, body) = (s.unit, s.body);
    let shown = move |u: &&UnitDef| (u.unit == 0 || u.unit == unit) && (u.body == 0 || u.body == body);
    def.into_iter()
        .flat_map(|d| &d.units)
        .filter(shown)
        .flat_map(|u| &u.pins)
}
