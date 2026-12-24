//! How long the largest boards take, and whether filling again after an edit gives what a fill from
//! nothing does.
//!
//! `cargo test -p ecad-fill --release --test speed -- --ignored --nocapture`

mod support;

use std::sync::Arc;
use std::time::Instant;

use ecad_fill::{Control, Filled, refill};
use ecad_model::{Board, Footprint, Point, TrackShape, ZoneFill};
use ecad_rules::ItemId;
use support::{Case, refilled_boards};

const LARGE: [&str; 2] = ["jetson-agx-thor-baseboard", "demos/vme-wren/vme-wren"];

/// Moves a track of another net across the edge of an area, so that its copper has to change.
fn move_a_track(board: &mut Board) {
    let area = board.zones.iter().find(|zone| !zone.fills.is_empty()).unwrap();
    let (copper, by) = (&area.fills[0], Point::mm(1.0, 1.0));
    let mut tracks = Arc::make_mut(&mut board.tracks).iter_mut();
    let track = tracks.find(|track| track.net != area.net).unwrap();
    track.layer = copper.layer;
    track.shape = TrackShape::Line {
        start: copper.outline[0] - by,
        end: copper.outline[0] + by,
    };
}

/// Moves the part with the most drilled pads, which go through the areas of every layer.
fn move_a_part(board: &mut Board) {
    let drilled = |part: &Arc<Footprint>| part.pads.iter().filter(|pad| pad.drill.is_some()).count();
    let part = Arc::make_mut(&mut board.footprints)
        .iter_mut()
        .max_by_key(|part| drilled(part));
    Arc::make_mut(part.unwrap()).place.at.x += 200_000;
}

fn all_fills(board: &Board, filled: &Filled) -> Vec<Vec<ZoneFill>> {
    let areas = 0..board.zones.len();
    areas.map(|n| filled.fills(ItemId::Zone(n as u32))).collect()
}

#[test]
#[ignore = "needs the corpus"]
fn large_boards() {
    let boards = refilled_boards();
    for path in boards
        .iter()
        .filter(|b| LARGE.iter().any(|l| b.to_string_lossy().contains(l)))
    {
        let mut case = Case::read(path).unwrap();
        let time = |work: &dyn Fn() -> Filled| {
            let start = Instant::now();
            let filled = work();
            (start.elapsed().as_secs_f64(), filled)
        };
        let runs: Vec<_> = (0..3).map(|_| time(&|| case.fill())).collect();
        let seconds: Vec<String> = runs.iter().map(|r| format!("{:.2}", r.0)).collect();
        println!(
            "{}: {} threads, filled in {} s",
            path.file_stem().unwrap().to_string_lossy(),
            rayon::current_num_threads(),
            seconds.join(", "),
        );
        let mut before = runs.into_iter().next().unwrap().1;
        for what in ["track", "part"] {
            let had = all_fills(&case.board, &before);
            if what == "track" {
                move_a_track(&mut case.board);
            } else {
                move_a_part(&mut case.board);
            }
            let (again, after) = time(&|| refill(&before, &case.board, &Control::default()).unwrap());
            let has = all_fills(&case.board, &after);
            let changed = had.iter().zip(&has).filter(|(had, has)| had != has).count();
            println!("  and again after moving a {what} in {again:.2} s, with new copper in {changed} areas");
            assert!(changed > 0 && has == all_fills(&case.board, &case.fill()));
            before = after;
        }
    }
}
