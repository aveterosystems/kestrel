//! Where the names of parts go on boards made up for it, judged by the design rule checks.

mod made;

#[path = "../../check/tests/boards/mod.rs"]
mod boards;

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind, Progress};
use ecad_edit::Command;
use ecad_model::*;
use ecad_place::{Names, place_names};
use ecad_rules::Rules;
use made::{board, change, put, small};

const SILK: LayerId = LayerId(5);
const MASK: LayerId = LayerId(6);
const FAB: LayerId = LayerId(7);

/// A board of a width and height in millimetres with resistors at places on it, each with its name on its own pads.
fn resistors(size: (f64, f64), places: &[(f64, f64)]) -> Board {
    let named = |n: usize| {
        let mut part = small(&format!("R{}", n + 1), 1, 2);
        part.pads.iter_mut().for_each(|pad| pad.layers.insert(MASK));
        part.properties[0].text = Some(Text {
            text: part.properties[0].value.clone(),
            layer: SILK,
            at: Point::ZERO,
            angle: 0.0,
            style: TextStyle {
                size: (mm(1.0), mm(1.0)),
                thickness: Some(mm(0.15)),
                bold: false,
                italic: false,
                mirrored: false,
                h: HAlign::Centre,
                v: VAlign::Middle,
                face: None,
            },
            room: None,
            knockout: false,
            outlines: None,
            visible: true,
            src: None,
        });
        part
    };
    let mut board = board(size, (0..places.len()).map(named).collect());
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Top,
    };
    Arc::make_mut(&mut board.layers).extend([
        layer("F.SilkS", LayerKind::Silk),
        layer("F.Mask", LayerKind::Mask),
        layer("F.Fab", LayerKind::Fab),
    ]);
    for (n, &(x, y)) in places.iter().enumerate() {
        put(&mut board, n, x, y);
    }
    board
}

/// Two rows of three with room between them.
fn roomy() -> Board {
    resistors(
        (24.0, 16.0),
        &[
            (6.0, 5.0),
            (12.0, 5.0),
            (18.0, 5.0),
            (6.0, 11.0),
            (12.0, 11.0),
            (18.0, 11.0),
        ],
    )
}

fn rules(board: &Board, settings: &DesignSettings) -> Rules {
    Rules::new(board, settings, boards::draw)
}

fn text(board: &Board, part: usize) -> &Text {
    board.footprints[part].properties[0].text.as_ref().unwrap()
}

fn change_text(board: &mut Board, part: usize, how: impl FnOnce(&mut Text)) {
    change(board, part, |f| how(f.properties[0].text.as_mut().unwrap()));
}

/// What the design rule checks find about the silkscreen.
fn findings(board: &Board, settings: &DesignSettings) -> usize {
    let checked = Checked::new(rules(board, settings), &Progress::default()).unwrap();
    let kinds = [Kind::SilkOverMask, Kind::SilkOverlap, Kind::SilkEdge];
    let is_silk = |kind: Kind| kinds.contains(&kind);
    checked.findings().into_iter().filter(|f| is_silk(f.kind)).count()
}

/// Places the names of some parts or all. There can't be more findings than before, and when it looks at all names, the
/// checks have to count the same as the engine.
fn place(board: &Board, which: Option<&[u32]>, settings: &DesignSettings) -> (Names, Board) {
    let names = place_names(&rules(board, settings), which, &|| true).unwrap();
    let after = Command::PlaceNames(names.places.clone()).on(board).unwrap().board;
    let counted = (findings(board, settings), findings(&after, settings));
    assert!(counted.1 <= counted.0, "{counted:?}");
    if names.looked_at == board.footprints.len() {
        assert_eq!(names.findings, counted);
    }
    (names, after)
}

fn place_all(board: &Board) -> (Names, Board) {
    place(board, None, &DesignSettings::default())
}

#[test]
fn names_on_pads_go_beside_their_own_parts() {
    let (names, after) = place_all(&roomy());
    assert_eq!((names.looked_at, names.places.len(), names.findings.1), (6, 6, 0));
    assert!(names.findings.0 >= 6, "each name was on a pad: {:?}", names.findings);
    assert!(names.unclear.is_empty() && names.places.iter().all(|place| place.letters.is_none()));
    for (n, f) in after.footprints.iter().enumerate() {
        let at = f.place.apply(text(&after, n).at);
        let nearest = after
            .footprints
            .iter()
            .min_by_key(|other| other.place.at.distance(at) as i64);
        assert_eq!(nearest.unwrap().reference(), f.reference());
        assert!(f.place.at.distance(at) < 3e6, "{}: {at:?}", f.reference());
    }
}

#[test]
fn names_are_read_from_two_directions_at_most() {
    let mut board = roomy();
    for (n, angle) in [180.0, 270.0, 45.0, -90.0, 30.0, 0.0].into_iter().enumerate() {
        change(&mut board, n, |f| f.place.angle = 15.0 * n as f64);
        // Clear of everything, so that only the angle is wrong.
        change_text(&mut board, n, |text| {
            (text.at, text.angle) = (Point::mm(0.0, -2.0), angle)
        });
    }
    let (_, after) = place_all(&board);
    for n in 0..6 {
        assert!(
            [0.0, 90.0].contains(&text(&after, n).angle),
            "{n}: {}",
            text(&after, n).angle
        );
    }
}

#[test]
fn names_that_are_fine_stay_and_the_same_comes_out_twice() {
    let board = roomy();
    let (names, after) = place_all(&board);
    assert_eq!(place_all(&board).0, names);
    assert_eq!(place_all(&after).0.places, []);
}

#[test]
fn hidden_names_and_those_on_other_layers_stay() {
    let mut board = roomy();
    change_text(&mut board, 0, |text| text.visible = false);
    change_text(&mut board, 1, |text| text.layer = FAB);
    change(&mut board, 2, |f| f.properties[0].text = None);
    let (names, _) = place(&board, Some(&[0, 1, 2]), &DesignSettings::default());
    assert_eq!(names, Names::default());
    assert_eq!(place_all(&board).0.looked_at, 3);
}

#[test]
fn a_part_beside_the_board_keeps_its_name() {
    let mut board = roomy();
    put(&mut board, 0, 60.0, 5.0);
    let (names, _) = place_all(&board);
    assert!(names.looked_at == 5 && names.places.iter().all(|place| place.part != 0));
}

#[test]
fn a_name_lost_beside_the_board_comes_back() {
    let mut board = roomy();
    change_text(&mut board, 0, |text| text.at = Point::mm(0.0, -30.0));
    let (_, after) = place(&board, Some(&[0]), &DesignSettings::default());
    assert!(text(&after, 0).at.distance(Point::ZERO) < 3e6);
    // There it would be a finding of its own.
    change_text(&mut board, 0, |text| text.style.size = (mm(0.5), mm(0.5)));
    let (names, _) = place(&board, Some(&[0]), &DesignSettings::default());
    assert_eq!(names.looked_at, 0);
}

#[test]
fn a_locked_part_keeps_its_name_unless_it_is_asked_for() {
    let mut board = roomy();
    change(&mut board, 0, |f| f.locked = true);
    let (names, after) = place_all(&board);
    assert_eq!((names.looked_at, text(&after, 0)), (5, text(&board, 0)));
    let (names, _) = place(&board, Some(&[0]), &DesignSettings::default());
    assert_eq!((names.places.len(), names.places[0].part), (1, 0));
}

#[test]
fn the_names_of_other_parts_are_kept_clear_of() {
    let mut board = roomy();
    // The name of the second lies where that of the first would go.
    let (_, best) = place(&board, Some(&[0]), &DesignSettings::default());
    let taken = best.footprints[0].place.apply(text(&best, 0).at) - board.footprints[1].place.at;
    change_text(&mut board, 1, |text| text.at = taken);
    let (names, after) = place(&board, Some(&[0]), &DesignSettings::default());
    assert_eq!((names.findings.1, text(&after, 1)), (0, text(&board, 1)));
    assert_ne!(text(&after, 0).at, text(&best, 0).at);
}

/// So close that a name of 1 mm fits between no two of them.
fn crowded() -> Board {
    let places: Vec<_> = (0..24)
        .map(|n| (3.0 + 2.2 * f64::from(n % 4), 2.0 + 1.4 * f64::from(n / 4)))
        .collect();
    resistors((12.6, 10.8), &places)
}

#[test]
fn letters_get_smaller_only_where_nothing_else_fits_and_never_below_the_limits() {
    let mut settings = DesignSettings::default();
    settings.limits.text_height = Some(mm(0.7));
    settings.limits.text_thickness = Some(mm(0.12));
    let (names, _) = place(&crowded(), None, &settings);
    let letters: Vec<_> = names.places.iter().filter_map(|place| place.letters).collect();
    assert!(!letters.is_empty() && names.findings.1 < names.findings.0, "{names:?}");
    let is_allowed = |&(height, pen): &(Nm, Nm)| (mm(0.7)..mm(1.0)).contains(&height) && pen >= mm(0.12);
    assert!(letters.iter().all(is_allowed), "{letters:?}");

    settings.limits.text_height = Some(mm(1.0));
    let (names, _) = place(&crowded(), None, &settings);
    assert!(names.places.iter().all(|place| place.letters.is_none()));
}

#[test]
fn a_name_without_a_clear_place_is_reported() {
    let mut board = resistors((3.0, 1.6), &[(1.5, 0.8)]);
    change(&mut board, 0, |f| {
        f.pads.iter_mut().for_each(|pad| pad.size = (mm(1.4), mm(1.4)))
    });
    let (names, _) = place_all(&board);
    assert_eq!(names.unclear, [0]);
    assert!(names.findings.1 > 0);
}

#[test]
fn boards_never_get_worse() {
    let mut state = 7u64;
    let mut dice = |most: u64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) % most
    };
    for _ in 0..30 {
        let count = 2 + dice(12);
        let places: Vec<_> = (0..count)
            .map(|_| (dice(120) as f64 / 10.0, dice(80) as f64 / 10.0))
            .collect();
        let mut board = resistors((12.0, 8.0), &places);
        for n in 0..places.len() {
            change(&mut board, n, |f| f.place.angle = 45.0 * dice(8) as f64);
            change_text(&mut board, n, |text| {
                text.at = Point::mm(dice(40) as f64 / 10.0 - 2.0, dice(40) as f64 / 10.0 - 2.0);
                text.angle = 90.0 * dice(4) as f64;
            });
        }
        place_all(&board);
    }
}

#[test]
fn it_stops_when_told_to() {
    assert_eq!(
        place_names(&rules(&roomy(), &DesignSettings::default()), None, &|| false),
        None
    );
}
