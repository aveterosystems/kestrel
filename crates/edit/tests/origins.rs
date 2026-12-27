//! Where the grid and the files for making the board start, as steps and in the file.

use ecad_edit::{Command, Error, History, Origin};
use ecad_kicad::{load_board, write_board};
use ecad_model::{Board, MM, Point};

#[test]
fn an_origin_is_set_and_brought_back() {
    let mut history = History::new(Board::default());
    let at = Point::new(100 * MM, 50 * MM);
    for (of, name) in [(Origin::Grid, "Set grid origin"), (Origin::Drill, "Set drill origin")] {
        let command = Command::Origin(of, Some(at));
        assert_eq!(command.name(), name);
        let change = history.apply(&command).unwrap().change;
        assert!(change.reoriginated && change.keeps_results());
        assert_eq!(of.of(history.board()), Some(at));
        assert!(
            history.apply(&command).unwrap().change.is_empty(),
            "it is there already"
        );
    }
    assert!(history.is_filled(), "no copper goes by them");
    assert!(history.undo().is_some_and(|change| change.reoriginated));
    assert_eq!(
        (history.board().grid_origin, history.board().drill_origin),
        (Some(at), None)
    );
    history.redo().unwrap();
    // The corner of the page is what a board without an origin has.
    history
        .apply(&Command::Origin(Origin::Grid, Some(Point::ZERO)))
        .unwrap();
    assert_eq!(history.board().grid_origin, None);
    let far = Command::Origin(Origin::Grid, Some(Point::new(3000 * MM, 0)));
    assert!(matches!(history.apply(&far), Err(Error::Unfit(_))));
}

/// Boards with one origin, without a setup, and with neither origin.
#[test]
fn origins_are_written_and_taken_out() {
    let folder = std::env::temp_dir().join(format!("ecad-origins-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("board.kicad_pcb");
    let head = "(kicad_pcb\n\t(version 20260206)\n\t(general\n\t\t(thickness 1.6)\n\t)\n\t(layers\n\t\t(0 \"F.Cu\" signal)\n\t\t(2 \
                \"B.Cu\" signal)\n\t)\n";
    let setups = [
        "",
        "\t(setup\n\t\t(pad_to_mask_clearance 0)\n\t\t(aux_axis_origin 1 2)\n\t\t(pcbplotparams\n\t\t\t(mirror no)\n\t\t)\n\t)\n",
        "\t(setup\n\t\t(pcbplotparams\n\t\t\t(mirror no)\n\t\t)\n\t)\n",
        "\t(setup\n\t\t(grid_origin 1 2)\n\t)\n",
    ];
    let places = [None, Some(Point::mm(1.0, 2.0)), Some(Point::mm(-100.5, 50.0001))];
    for setup in setups {
        std::fs::write(&path, format!("{head}{setup})\n")).unwrap();
        let loaded = load_board(&path).unwrap();
        for (grid, drill) in places.iter().flat_map(|&grid| places.map(|drill| (grid, drill))) {
            let mut history = History::new(loaded.board.clone());
            history.apply(&Command::Origin(Origin::Grid, grid)).unwrap();
            history.apply(&Command::Origin(Origin::Drill, drill)).unwrap();
            let text = write_board(&loaded, history.board()).unwrap().to_bytes().into_owned();
            let again = folder.join("again.kicad_pcb");
            std::fs::write(&again, &text).unwrap();
            let board = load_board(&again).unwrap().board;
            let text = String::from_utf8_lossy(&text);
            assert_eq!((board.grid_origin, board.drill_origin), (grid, drill), "{text}");
            let place = |word: &str| text.find(word).unwrap_or(0);
            if text.contains("pcbplotparams") {
                assert!(place("grid_origin") < place("(pcbplotparams"), "{text}");
                assert!(place("aux_axis_origin") < place("(pcbplotparams"), "{text}");
            }
            if grid.is_some() && drill.is_some() && setup.len() < 60 {
                assert!(place("aux_axis_origin") < place("(grid_origin"), "{text}");
            }
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
