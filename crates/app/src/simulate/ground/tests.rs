use ecad_edit::{Command, Item};
use ecad_model::Schematic;
use gpui::TestAppContext;

use super::Shown;
use crate::{
    design::Design,
    simulate::{ResultKind, signals::Stroke},
    workspace::tests::open,
};

/// A signal on the upper layer over a ground that a track of another net cuts.
const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
    (net 0 "") (net 1 "SIG") (net 2 "GND") (net 3 "LOUD")
    (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (segment (start 10 20) (end 50 20) (width 0.2) (layer "F.Cu") (net 1) (uuid "a"))
    (segment (start 30 12) (end 30 28) (width 0.2) (layer "B.Cu") (net 3) (uuid "b"))
    (zone (net 2) (net_name "GND") (layer "B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.4))
        (min_thickness 0.1) (fill yes) (polygon (pts (xy 0 0) (xy 60 0) (xy 60 40) (xy 0 40)))
        (filled_polygon (layer "B.Cu") (pts (xy 0 0) (xy 29.5 0) (xy 29.5 40) (xy 0 40)))
        (filled_polygon (layer "B.Cu") (pts (xy 30.5 0) (xy 60 0) (xy 60 40) (xy 30.5 40)))
        (filled_polygon (layer "B.Cu") (pts (xy 29.5 0) (xy 30.5 0) (xy 30.5 11.5) (xy 29.5 11.5)))
        (filled_polygon (layer "B.Cu") (pts (xy 29.5 28.5) (xy 30.5 28.5) (xy 30.5 40) (xy 29.5 40)))))"#;

fn design() -> Design {
    let path = std::env::temp_dir().join(format!("ecad-ground-app-{}.kicad_pcb", std::process::id()));
    std::fs::write(&path, BOARD).unwrap();
    let board = ecad_kicad::load_board(&path).unwrap().board;
    std::fs::remove_file(path).unwrap();
    Design::new(board, Schematic::default())
}

#[gpui::test]
fn the_ground_is_looked_at_by_itself_and_again_after_an_edit(cx: &mut TestAppContext) {
    let (view, cx) = open(design(), cx);
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let found = w.simulation.ground.found.clone().unwrap();
        assert_eq!((found.runs.len(), found.cuts.len(), found.returns.len()), (1, 1, 1));
        w.simulate(ResultKind::Ground, cx);
        // One number on the board for each net in the list, and no way round before one is chosen.
        let marks = w.ground_marks();
        assert_eq!(marks.places.len(), 1);
        assert!(marks.lines.is_empty() && !w.shows_way_back());

        w.show_on_ground(Shown::Return(0), cx);
        let worst = &found.returns[0].detours[0];
        assert_eq!(w.design.facts.copper[w.board_shows.layer], worst.layer);
        let strokes: Vec<Stroke> = w.ground_marks().lines.iter().map(|line| line.0).collect();
        assert_eq!(strokes, [Stroke::Missing, Stroke::Round]);
        assert_eq!(w.marks_legend().len(), 2);
        w.split_in_3d = true;
        assert!(w.marks_legend().is_empty(), "nothing is marked in 3D");
        w.split_in_3d = false;

        // The marks go at once, as the board they are about has gone. The figures stay until there are others.
        let signal = vec![Item::Track(0)];
        assert!(w.edit(&Command::Delete { items: signal }, cx).is_some());
        assert!(w.simulation.ground.is_old && w.ground_marks().places.is_empty());
        assert!(w.simulation.ground.found.is_some());
    });
    cx.run_until_parked();
    view.update(cx, |w, _| {
        let ground = &w.simulation.ground;
        assert!(!ground.is_old && ground.found.as_ref().unwrap().returns.is_empty());
    });
}
