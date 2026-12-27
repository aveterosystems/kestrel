//! The limits of the board, changed as one step, with the way back.

use ecad_edit::{Command, Error, History};
use ecad_model::{Board, Limits, mm};

#[test]
fn limits_are_changed_and_brought_back() {
    let mut board = Board::default();
    std::sync::Arc::make_mut(&mut board.limits).mask_margin = 5;
    let mut history = History::new(board);
    assert!(history.is_filled());
    let to = Limits {
        clearance: Some(mm(0.1)),
        hole: Some(mm(0.2)),
        mask_margin: 7,
        ..Limits::default()
    };
    let outcome = history.apply(&Command::Limits(Box::new(to.clone()))).unwrap();
    assert!(outcome.change.relimited && !outcome.change.is_empty());
    assert_eq!(
        (history.board().limits.clearance, history.board().limits.hole),
        (to.clearance, to.hole)
    );
    assert_eq!(
        history.board().limits.mask_margin,
        5,
        "it isn't among those of the project"
    );
    assert!(!history.is_filled(), "the copper goes by them");

    assert!(history.apply(&Command::Limits(Box::new(to))).unwrap().change.is_empty());
    for wrong in [-1, mm(10.0) + 1] {
        let wrong = Limits {
            edge_clearance: Some(wrong),
            ..Limits::default()
        };
        assert!(matches!(
            history.apply(&Command::Limits(Box::new(wrong))),
            Err(Error::Unfit(_))
        ));
    }
    assert!(history.undo().is_some_and(|change| change.relimited));
    assert_eq!(history.board().limits.hole, None);
    assert!(history.redo().is_some());
    assert_eq!(history.board().limits.hole, Some(mm(0.2)));
}
