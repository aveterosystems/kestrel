//! What closes the holes of vias, changed, saved and read again, by this program and by KiCad's.

mod common;

use common::*;
use ecad_edit::*;
use ecad_kicad::{load_board, write_board};
use ecad_model::*;

const FILLED_AND_CAPPED: Cover = Cover {
    tented: [Some(false), Some(false)],
    covered: [Some(false), Some(false)],
    plugged: [Some(false), Some(false)],
    filled: Some(true),
    capped: Some(true),
};

/// The board read from what was written for it.
fn saved_and_read(board: &Board, folder: &Folder) -> Board {
    let loaded = load(&small());
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, write_board(&loaded, board).unwrap().to_bytes()).unwrap();
    load_board(&path).unwrap().board
}

#[test]
fn a_changed_cover_is_saved_in_kicads_words_and_read_back() {
    let (loaded, folder) = (load(&small()), Folder::new("cover"));
    let set = |to| Command::Set {
        items: vec![Item::Via(0), Item::Via(1)],
        to,
    };
    let board = edited(&loaded, &[set(Setting::Cover(FILLED_AND_CAPPED))]);
    let text = written(&loaded, &board);
    assert!(
        text.contains("(filling yes)") && text.contains("(capping yes)"),
        "{text}"
    );
    let read = saved_and_read(&board, &folder);
    assert_eq!([read.vias[0].cover, read.vias[1].cover], [FILLED_AND_CAPPED; 2]);
    let one_part = edited(&loaded, &[set(Setting::CoverPart(CoverPart::Tented(1), Some(false)))]);
    let read = saved_and_read(&one_part, &folder);
    assert_eq!(read.vias[0].cover.tented, [None, Some(false)]);
    let back = edited(
        &loaded,
        &[
            set(Setting::Cover(FILLED_AND_CAPPED)),
            set(Setting::Cover(Cover::default())),
        ],
    );
    assert_eq!(
        written(&loaded, &back),
        written(&loaded, &loaded.board),
        "nothing is left of it"
    );
}

#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_the_cover_that_was_saved() {
    let (loaded, folder) = (load(&small()), Folder::new("cover-kicad"));
    let to = Setting::CoverPart(CoverPart::Plugged(0), Some(true));
    let board = edited(
        &loaded,
        &[Command::Set {
            items: vec![Item::Via(0)],
            to,
        }],
    );
    let path = folder.0.join("a.kicad_pcb");
    let text = written(&loaded, &board);
    // The small board has a word that KiCad does not know, to see that it is kept.
    let known: Vec<&str> = text.lines().filter(|l| !l.contains("(future_word")).collect();
    std::fs::write(&path, known.join("\n")).unwrap();
    // KiCad writes the board again as it understood it.
    let path_text = path.to_string_lossy();
    assert!(kicad(&["pcb", "upgrade", "--force", &path_text]));
    let read = load_board(&path).unwrap().board;
    // KiCad puts the vias in another order.
    let at = |via: &Via| via.at == loaded.board.vias[0].at;
    let (changed, other): (Vec<&Via>, Vec<&Via>) = read.vias.iter().partition(|via| at(via));
    assert_eq!(changed[0].cover.plugged, [Some(true), None]);
    assert_eq!(other[0].cover, Cover::default());
}

#[test]
fn a_via_pushed_aside_by_a_route_is_changed_where_it_is_in_the_file() {
    let loaded = load(&small());
    let mut moved = loaded.board.vias[0].clone();
    moved.at.x += MM;
    let route = Command::Route {
        what: Laying::Route,
        remove: vec![Item::Via(0)],
        add: vec![New::Via(moved)],
    };
    let (before, after) = (
        written(&loaded, &loaded.board),
        written(&loaded, &edited(&loaded, &[route])),
    );
    let changed: Vec<_> = before.lines().zip(after.lines()).filter(|(a, b)| a != b).collect();
    assert_eq!(before.lines().count(), after.lines().count(), "{after}");
    assert_eq!(changed.len(), 1, "only the place of the via changes: {changed:?}");
}
