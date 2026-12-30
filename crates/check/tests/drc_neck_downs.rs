//! Neck-downs by hand: narrow tracks at pads are let through up to their longest length, and nowhere else. KiCad has
//! no such check to compare with. How its own answer differs is in `net_rules_kicad_small`.

mod sketch;

use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind, Limit, Progress};
use ecad_model::{Board, MM, NeckDown, NetId, Nm, Track, mm};
use ecad_rules::{ItemId, NetRange};
use sketch::*;

const NARROW: f64 = 0.15;

fn part(reference: &str, x: f64) -> String {
    format!(
        "(footprint \"P\" (layer \"F.Cu\") (at {x} 0) (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\")) {})",
        pad(1)
    )
}

/// Net A with at least 0.3 mm, and 0.15 mm for up to 1 mm from a pad.
fn checked(body: &str, min: Option<f64>) -> Checked {
    checked_to(body, min, MM)
}

fn checked_to(body: &str, min: Option<f64>, longest: Nm) -> Checked {
    let (mut board, settings) = Files::new("necks", body, "", "", "[]").load();
    let rules = ecad_rules::Rules::new(&board, &settings, no_text);
    let mut own = rules.net_rules(NetId(1));
    own.track_width = NetRange {
        min: min.map(mm),
        usual: Some(mm(0.4)),
        max: None,
    };
    own.routing.neck = Some(NeckDown {
        width: mm(NARROW),
        longest,
    });
    let done = rules.change_nets(&[(NetId(1), own)]).unwrap();
    (board.custom_rules, board.net_routing) = (done.custom_rules, done.net_routing);
    full(&board, &settings)
}

/// The kind of a finding, what it is about, the limit and what there is.
type Said = (Kind, Vec<ItemId>, Option<Limit>, Option<i64>);

/// What is said of widths and neck-downs.
fn said(checked: &Checked) -> Vec<Said> {
    let is_ours = |f: &Finding| matches!(f.kind, Kind::NeckDownLength | Kind::TrackWidth);
    let findings = checked.findings().into_iter().filter(is_ours);
    findings.map(|f| (f.kind, f.items, f.wanted, f.found)).collect()
}

fn too_long(track: u32, pad: u32, found: f64) -> Said {
    let items = vec![ItemId::Track(track), ItemId::Pad(pad, 0)];
    (Kind::NeckDownLength, items, Some(Limit::AtMost(MM)), Some(mm(found)))
}

#[test]
fn a_neck_may_be_as_long_as_it_says_and_no_longer() {
    // The pad reaches to 0.5 mm, so the neck ends 1 mm further at 1.5 mm.
    let neck = |end: f64| {
        part("R1", 0.0) + &wide_track(1, (0.0, 0.0), (end, 0.0), NARROW) + &wide_track(1, (end, 0.0), (9.0, 0.0), 0.4)
    };
    assert_eq!(said(&checked(&neck(1.5), Some(0.3))), []);
    assert_eq!(said(&checked(&neck(1.6), Some(0.3))), [too_long(0, 0, 1.1)]);
    // A track of the width of a neck-down is one without a least width too.
    assert_eq!(said(&checked(&neck(1.6), None)), [too_long(0, 0, 1.1)]);
    assert_eq!(said(&checked(&neck(1.5), None)), []);
    // One of any length is never too long.
    assert_eq!(said(&checked_to(&neck(8.0), Some(0.3), Nm::MAX)), []);
}

#[test]
fn the_length_runs_along_corners_and_through_vias() {
    let corner =
        part("R1", 0.0) + &wide_track(1, (0.0, 0.0), (1.0, 0.0), NARROW) + &wide_track(1, (1.0, 0.0), (1.0, 0.7), 0.2);
    assert_eq!(said(&checked(&corner, Some(0.3))), [too_long(1, 0, 1.2)]);
    // The ring of the via, 0.25 mm of it on either side, is not narrow.
    let through =
        corner + &via(1, (1.0, 0.7), 0.5, 0.3) + &wide_track(1, (1.0, 0.7), (1.0, 2.0), NARROW).replace("F.Cu", "B.Cu");
    let found = said(&checked(&through, Some(0.3)));
    assert_eq!(
        (found.len(), &found[0].1),
        (1, &vec![ItemId::Track(2), ItemId::Pad(0, 0)])
    );
    let found = found[0].3.unwrap();
    assert!((found - mm(0.95 + 1.05)).abs() < 1000, "{found}");
}

#[test]
fn between_two_pads_each_has_its_own_half() {
    // Pads of 0.5 mm half width that are 3 mm apart leave 2 mm, a millimetre for each.
    let between = |apart: f64| part("R1", 0.0) + &part("R2", apart) + &wide_track(1, (0.0, 0.0), (apart, 0.0), NARROW);
    assert_eq!(said(&checked(&between(3.0), Some(0.3))), []);
    let found = said(&checked(&between(3.4), Some(0.3)));
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].0, found[0].3), (Kind::NeckDownLength, Some(mm(1.2))));
}

#[test]
fn narrow_tracks_away_from_pads_are_still_too_narrow() {
    let lone =
        part("R1", 0.0) + &wide_track(1, (0.0, 0.0), (3.0, 0.0), 0.4) + &wide_track(1, (3.0, 0.0), (3.5, 0.0), 0.2);
    let found = said(&checked(&lone, Some(0.3)));
    let wanted = Some(Limit::AtLeast(mm(0.3)));
    assert_eq!(
        found,
        [(Kind::TrackWidth, vec![ItemId::Track(1)], wanted, Some(mm(0.2)))]
    );
    // Narrower than the neck-down may be is a fault right at a pad.
    let thin = part("R1", 0.0) + &wide_track(1, (0.0, 0.0), (1.0, 0.0), 0.1);
    let found = said(&checked(&thin, Some(0.3)));
    assert_eq!(
        found,
        [(Kind::TrackWidth, vec![ItemId::Track(0)], wanted, Some(mm(0.1)))]
    );
    // Another net has none.
    let other = wide_track(2, (0.0, 5.0), (1.0, 5.0), 0.1);
    assert_eq!(said(&checked(&other, Some(0.3)))[0].0, Kind::TrackWidth);
}

#[test]
fn an_edit_is_checked_as_the_whole_board_is() {
    let body = part("R1", 0.0) + &wide_track(1, (0.0, 0.0), (1.4, 0.0), NARROW);
    let mut state = checked(&body, Some(0.3));
    assert_eq!(said(&state), []);
    let longer = |end: f64| Board {
        tracks: Arc::new(vec![Track {
            shape: ecad_model::TrackShape::Line {
                start: ecad_model::Point::ZERO,
                end: ecad_model::Point::new(mm(end), 0),
            },
            ..state.rules().board().tracks[0]
        }]),
        ..state.rules().board().clone()
    };
    let (long, short) = (longer(2.0), longer(1.0));
    assert!(state.update(&long, &Progress::default()));
    assert_eq!(said(&state), [too_long(0, 0, 1.5)]);
    assert!(state.update(&short, &Progress::default()));
    assert_eq!(said(&state), []);
}
