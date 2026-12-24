//! How long the largest boards take, and whether filling again after an edit gives what a fill from
//! nothing does.
//!
//! `cargo test -p ecad-fill --release --test speed -- --ignored --nocapture`

mod support;

use std::sync::Arc;
use std::time::Instant;

use ecad_fill::{AreaId, Changed, Control, Filled, fill, refill};
use ecad_model::{Board, LayerSet, Point, Rect, TrackShape, ZoneFill};
use support::{Case, refilled_boards};

const LARGE: [&str; 2] = ["jetson-agx-thor-baseboard", "demos/vme-wren/vme-wren"];

/// Moves a track in the middle of the list, on a layer with areas, and says where it was and is.
fn move_a_track(board: &mut Board) -> [Changed; 2] {
    let zones = board.zones.iter().filter(|z| z.keepout.is_none());
    let poured = LayerSet(zones.fold(0, |all, z| all | z.layers.0));
    let tracks = Arc::make_mut(&mut board.tracks);
    let count = tracks.len();
    let mut lines = tracks.iter_mut().skip(count / 2).filter(|t| poured.contains(t.layer));
    let line = lines.find_map(|t| match &mut t.shape {
        TrackShape::Line { start, end } => Some((start, end, t.width, t.layer)),
        TrackShape::Arc(_) => None,
    });
    let (start, end, width, layer) = line.unwrap();
    let place = |a: &Point, b: &Point| Changed {
        bounds: Rect::around([*a, *b]).grown(width / 2),
        layers: [layer].into_iter().collect(),
    };
    let before = place(start, end);
    let by = Point::new(200_000, 0);
    (*start, *end) = (*start + by, *end + by);
    [before, place(start, end)]
}

fn all_fills(board: &Board, filled: &Filled) -> Vec<Vec<ZoneFill>> {
    let areas = 0..board.zones.len();
    areas.map(|n| filled.fills(AreaId::on_board(n))).collect()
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
        let runs: Vec<_> = (0..3)
            .map(|_| time(&|| case.job(|job| fill(job, &Control::default())).unwrap()))
            .collect();
        let seconds: Vec<String> = runs.iter().map(|r| format!("{:.2}", r.0)).collect();
        let before = runs.into_iter().next().unwrap().1;
        let changed = move_a_track(&mut case.board);
        let (again, after) = time(&|| {
            case.job(|job| refill(job, &before, &changed, &Control::default()))
                .unwrap()
        });
        println!(
            "{}: {} threads, filled in {} s, and again after moving a track in {again:.2} s",
            path.file_stem().unwrap().to_string_lossy(),
            rayon::current_num_threads(),
            seconds.join(", "),
        );
        let whole = case.fill();
        assert!(all_fills(&case.board, &after) == all_fills(&case.board, &whole));
    }
}
