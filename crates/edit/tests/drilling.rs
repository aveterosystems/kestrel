//! Back drills and test points, set, undone, saved and read again, by this program and by KiCad's.

mod common;

use common::*;
use ecad_edit::*;
use ecad_kicad::load_board;
use ecad_model::*;

/// From the bottom, taking B.Cu and In2.Cu of the small board.
fn from_below(width: Nm) -> Option<BackDrill> {
    Some(BackDrill {
        width,
        span: (LayerId(3), LayerId(2)),
    })
}

fn set(items: Vec<Item>, to: Setting) -> Command {
    Command::Set { items, to }
}

/// The text with every run of spaces and lines as one space, as KiCad's own formatting differs only in that.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn saved_and_read(loaded: &ecad_kicad::LoadedBoard, board: &Board, folder: &Folder) -> Board {
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, written(loaded, board)).unwrap();
    load_board(&path).unwrap().board
}

#[test]
fn a_back_drill_on_a_via_is_set_undone_and_saved() {
    let (loaded, folder) = (load(&small()), Folder::new("backdrill"));
    let mut h = History::new(loaded.board.clone());
    step(
        &mut h,
        set(vec![Item::Via(0)], Setting::BackDrill(1, from_below(500_000))),
    );
    let text = flat(&written(&loaded, h.board()));
    assert!(
        text.contains(r#"(drill 0.3) (tertiary_drill (size 0.5) (layers "B.Cu" "In2.Cu") )"#),
        "{text}"
    );
    let read = saved_and_read(&loaded, h.board(), &folder);
    assert_eq!(
        read.vias[0].machining.as_deref().unwrap().back_drills,
        [None, from_below(500_000)]
    );
    step(&mut h, set(vec![Item::Via(0)], Setting::BackDrillWidth(1, 450_000)));
    let drills = h.board().vias[0].machining.as_deref().unwrap().back_drills;
    assert_eq!(drills, [None, from_below(450_000)]);
    let on_top = h.apply(&set(vec![Item::Via(0)], Setting::BackDrillWidth(0, 450_000)));
    assert!(on_top.is_err(), "nothing selected has a drill from the top");
    step(&mut h, set(vec![Item::Via(0)], Setting::BackDrill(1, None)));
    assert_eq!(h.board().vias[0].machining, None);
    assert_eq!(
        written(&loaded, h.board()),
        written(&loaded, &loaded.board),
        "nothing is left of it"
    );
}

#[test]
fn a_back_drill_that_does_not_fit_is_refused() {
    let mut h = history();
    let refused = [
        // No wider than the hole.
        set(vec![Item::Via(0)], Setting::BackDrill(1, from_below(300_000))),
        // The blind via does not reach the bottom.
        set(vec![Item::Via(1)], Setting::BackDrill(1, from_below(500_000))),
        // It would take all of the hole.
        set(
            vec![Item::Via(0)],
            Setting::BackDrill(
                1,
                Some(BackDrill {
                    width: 500_000,
                    span: (LayerId(3), LayerId(0)),
                }),
            ),
        ),
    ];
    for command in refused {
        assert!(h.apply(&command).is_err(), "{command:?}");
    }
    assert_eq!(h.board().vias[0].machining, None);
}

#[test]
fn the_holes_of_a_part_are_back_drilled_and_its_pads_made_test_points() {
    let (loaded, folder) = (load(&small()), Folder::new("testpoint"));
    let mut h = History::new(loaded.board.clone());
    step(
        &mut h,
        Command::Lock {
            items: vec![J1],
            locked: false,
        },
    );
    step(&mut h, set(vec![J1], Setting::BackDrill(1, from_below(1_200_000))));
    step(&mut h, set(vec![J1, R1], Setting::TestPoint(true)));
    let pad = &part(h.board(), "J1").pads[0];
    assert_eq!(pad.used_as, PadUse::TestPoint);
    assert!(
        part(h.board(), "R1")
            .pads
            .iter()
            .all(|p| p.used_as == PadUse::TestPoint)
    );
    let text = flat(&written(&loaded, h.board()));
    assert!(
        text.contains(
            r#"(drill 1) (tertiary_drill (size 1.2) (layers "B.Cu" "In2.Cu") ) (property pad_prop_testpoint)"#
        ),
        "{text}"
    );
    let read = saved_and_read(&loaded, h.board(), &folder);
    let pad = &part(&read, "J1").pads[0];
    assert_eq!(
        (pad.used_as, pad.machining.as_deref().unwrap().back_drills[1]),
        (PadUse::TestPoint, from_below(1_200_000))
    );
    step(&mut h, set(vec![J1, R1], Setting::TestPoint(false)));
    assert!(!written(&loaded, h.board()).contains("pad_prop_testpoint"));
}

#[test]
fn a_locked_part_is_still_marked_as_a_test_point() {
    let mut h = history();
    step(&mut h, set(vec![J1], Setting::TestPoint(true)));
    assert_eq!(part(h.board(), "J1").pads[0].used_as, PadUse::TestPoint);
}

#[test]
fn a_back_drill_is_on_the_side_it_starts_from_whatever_its_word() {
    let folder = Folder::new("backdrill-word");
    let text = std::fs::read_to_string(small()).unwrap().replacen(
        "(drill 0.3)\n\t\t(layers \"F.Cu\" \"B.Cu\")",
        "(drill 0.3) (tertiary_drill (size 0.5) (layers \"F.Cu\" \"In1.Cu\")) (layers \"F.Cu\" \"B.Cu\")",
        1,
    );
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    let board = load_board(&path).unwrap().board;
    let drills = board.vias[0].machining.as_deref().unwrap().back_drills;
    let from_above = BackDrill {
        width: 500_000,
        span: (LayerId(0), LayerId(1)),
    };
    assert_eq!(drills, [Some(from_above), None]);
}
