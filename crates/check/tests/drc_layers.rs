//! Things on copper layers that the board does not have. KiCad 10.0.0 finds the same on these.

mod sketch;

use std::sync::Arc;

use ecad_check::drc::{Kind, Progress};
use ecad_model::Point;
use ecad_rules::ItemId;
use sketch::*;

#[test]
fn copper_on_a_layer_that_is_not_there_is_found() {
    let lost = track(1, (1.0, 0.0), (5.0, 0.0)).replace("F.Cu", "In3.Cu");
    let blind = "(via blind (at 10 0) (size 0.8) (drill 0.3) (layers \"F.Cu\" \"In4.Cu\") (net 1))";
    let part = "(footprint \"X\" (layer \"F.Cu\") (at 60 60 90)
        (fp_line (start 2 0) (end 5 0) (stroke (width 0.2) (type solid)) (layer \"In6.Cu\")))";
    let fine = track(1, (0.0, 9.0), (5.0, 9.0)) + &via(1, (9.0, 9.0), 0.8, 0.3);
    let body = lost + blind + part + &fine;
    let (mut board, settings) = Files::new("layers", &body, "", "", "[]").load();
    let mut checked = full(&board, &settings);
    let told = |checked: &ecad_check::drc::Checked| {
        let found = checked.findings().into_iter().filter(|f| f.kind == Kind::DisabledLayer);
        found
            .map(|f| (f.note.unwrap().into(), f.items, f.at))
            .collect::<Vec<(String, _, _)>>()
    };
    let track = ("track on In3.Cu".to_owned(), vec![], Point::mm(1.0, 0.0));
    let via = ("via on In4.Cu".to_owned(), vec![ItemId::Via(0)], Point::mm(10.0, 0.0));
    let drawing = (
        "drawing on In6.Cu".to_owned(),
        vec![ItemId::Footprint(0)],
        Point::mm(60.0, 58.0),
    );
    assert_eq!(told(&checked), [track.clone(), via, drawing]);

    // What goes takes its findings with it. The track is on no layer that could be edited.
    Arc::make_mut(&mut board.vias).remove(0);
    Arc::make_mut(&mut board.footprints).clear();
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(told(&checked), [track]);
}
