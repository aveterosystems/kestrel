//! Cables at connectors: what they carry, which pins they are at, and how sure they are.

use ecad_model::*;
use ecad_sim::*;

use crate::faults::complaint;
use crate::small_boards::*;
use crate::{close, pair, solve};

fn cable(part: &str, mm2: f64) -> Cable {
    Cable {
        part: part.into(),
        mm2,
        ..Default::default()
    }
}

fn hot(b: &Board, s: &Setup) -> Heat {
    (*solve(b, s, Study::Both).unwrap().heat.unwrap()).clone()
}

#[test]
fn a_cable_carries_what_the_pins_deliver() {
    let (b, mut s) = pair();
    let without = hot(&b, &s);
    s.cables = vec![cable("J1", 1.5), cable("U1", 1.5)];
    // The currents are known, so this figure is not needed.
    s.cables[0].amps = Some(9.0);
    let h = hot(&b, &s);
    for c in &h.cables {
        close(c.amps, 2.0, 1e-3);
        assert!(c.watts > 0.0 && c.far > 20.0 && c.end > c.far, "{c:?}");
    }
    assert!(h.hottest[0].celsius < without.hottest[0].celsius);
    assert_eq!(without.out[4], 0.0);
}

/// Two pads with one number are one pin with one wire, and two numbers share the current.
#[test]
fn every_pin_has_a_wire_of_its_own() {
    let amps = |second: &str| {
        let (mut b, mut s) = pair();
        let lands =
            [("1", 10.0), (second, 20.0)].map(|(n, x)| smd(n, Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, A, F));
        add(&mut b, part("J2", Point::ZERO, lands.to_vec()));
        // The current comes in at J2 and all of it leaves at U1.
        s.sources[0].from = Pins {
            part: "J2".into(),
            net: "A".into(),
            pads: vec![],
        };
        // The strip between the two has 5 mΩ, so pins of this much share the current almost evenly.
        s.sources[0].pin_ohms = 0.1;
        s.cables = vec![cable("J2", 1.5)];
        hot(&b, &s).cables[0].amps
    };
    close(amps("1"), 2.0, 1e-3);
    close(amps("2"), 1.0, 0.05);
}

/// Pads that hold a connector to the board have no wire, unless the user says so.
#[test]
fn mounting_pads_have_no_wire() {
    let (mut b, mut s) = pair();
    let lands = [("1", 10.0), ("MP", 20.0)].map(|(n, x)| smd(n, Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, A, F));
    add(&mut b, part("J2", Point::ZERO, lands.to_vec()));
    let mut watts = |pads: &[&str]| {
        s.cables = vec![Cable {
            pads: pads.iter().map(|p| p.to_string()).collect(),
            ..cable("J2", 1.5)
        }];
        hot(&b, &s).cables[0].watts
    };
    close(watts(&[]), watts(&["1"]), 1e-6);
    assert!(watts(&["1", "MP"]) > 1.05 * watts(&["1"]));
}

#[test]
fn another_size_keeps_the_mesh_and_gives_the_same_answer() {
    let (b, mut s) = pair();
    s.cables = vec![cable("J1", 0.5)];
    let ask = |solver: &mut Solver, s: &Setup| {
        let made = solver.solve(s, Study::Both, &Aim::default(), &Control::default(), |_| ());
        made.unwrap().heat.unwrap().cables[0].watts
    };
    let mut kept = Solver::new(&b);
    let thin = ask(&mut kept, &s);
    (s.cables[0].mm2, s.cables[0].bare) = (10.0, true);
    let thick = ask(&mut kept, &s);
    assert!(thick > 1.1 * thin, "{thick} {thin}");
    close(thick, ask(&mut Solver::new(&b), &s), 1e-3);
}

/// The range for a guessed size holds what the sizes on either side give.
#[test]
fn a_guessed_size_is_less_sure() {
    let (b, mut s) = pair();
    s.cables = vec![cable("J1", 2.5)];
    let sure = hot(&b, &s);
    s.cables[0].guessed = true;
    let guessed = hot(&b, &s);
    let [sure, guessed] = [sure, guessed].map(|h| h.hottest[0].clone());
    close(sure.celsius, guessed.celsius, 1e-6);
    assert!(guessed.within > sure.within, "{guessed:?} {sure:?}");
    let more = (guessed.within.powi(2) - sure.within.powi(2)).sqrt();
    for mm2 in [1.5, 4.0] {
        s.cables[0].mm2 = mm2;
        let moved = hot(&b, &s).at(F, guessed.at).unwrap() - guessed.celsius;
        assert!(
            moved.abs() < more,
            "{mm2} mm²: {moved} K, and {more} K were allowed for"
        );
    }
}

#[test]
fn a_cable_that_cannot_be_is_told() {
    let (b, s) = pair();
    let tell = |change: &dyn Fn(&mut Cable), want: &str| {
        let mut s = s.clone();
        s.cables = vec![cable("J1", 1.5)];
        change(&mut s.cables[0]);
        let text = complaint(&b, &s, Study::Both);
        assert!(text.contains(want), "“{text}” does not say “{want}”");
    };
    tell(&|c| c.part = "J9".into(), "J9 isn't on this board");
    tell(&|c| c.pads = vec!["7".into()], "J1 has no pad 7");
    tell(&|c| c.mm2 = 0.0, "Cable at J1: size must be greater than 0");
    tell(&|c| c.mm2 = f64::NAN, "size must be greater than 0");
    tell(&|c| c.amps = Some(-1.0), "current can't be negative");
    tell(&|c| c.mm2 = 1e-4, "The cable at J1 is far too thin for 2.0 A");
}
