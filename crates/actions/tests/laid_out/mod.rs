//! What a placed board is measured by.
//!
//! - this file: all the figures of one board, and its areas
//! - `spread`: how the parts lie to each other
//! - `routed`: what our router makes of it

mod routed;
mod spread;

use std::fmt;
use std::sync::Arc;

use ecad_actions::needs::needs_of;
use ecad_model::{Board, Rect, Schematic, to_mm};
use ecad_needs::{Measured, judge};
use ecad_place::measure;
use ecad_rules::{BoardEdge, shape::twice_area};

use crate::demos::{Demo, faults_of};
use routed::Routed;
use spread::Spread;

/// What KiCad finds where parts are too close to each other.
const OVERLAPS: [&str; 3] = ["courtyards_overlap", "pth_inside_courtyard", "npth_inside_courtyard"];
/// And what it finds of tracks, or of parts that leave them no room.
const ERRORS: [&str; 10] = [
    "shorting_items",
    "clearance",
    "tracks_crossing",
    "hole_clearance",
    "hole_to_hole",
    "copper_edge_clearance",
    "items_not_allowed",
    "starved_thermal",
    "track_width",
    "annular_width",
];

/// Everything that is said of one board.
pub struct Figures {
    name: String,
    who: &'static str,
    parts: usize,
    layers: usize,
    /// How long it took to place, in seconds.
    seconds: f64,
    spread: Spread,
    needs: Needs,
    /// By `ecad_place`: the estimated length of the tracks in millimetres, crossings and crowding.
    estimated: (f64, usize, f64),
    overlaps: usize,
    errors: usize,
    routed: Option<Routed>,
}

/// How well the needs of the circuit are met.
struct Needs {
    met: usize,
    /// How many have a figure to be met.
    with_limit: usize,
    /// From the parts to the pins they belong at, on average, in millimetres.
    near: f64,
    /// Round the loops of switched current, on average, in millimetres.
    loops: f64,
}

impl Figures {
    pub const HEAD: &str = "board\twho\tparts\tlayers\tplaced s\tgap p10\tgap p50\tuneven\tneeds met\tnear mm\tloop mm\testimate \
        mm\tcrossings\tcrowding\toverlaps\terrors\tnets\tof\topen\tlength mm\tvias\troute s";

    pub fn of(demo: &Demo, board: &Board, schematic: &Schematic, who: &'static str, seconds: f64) -> Self {
        let rules = demo.rules(board);
        let routed = (std::env::var("ROUTE").as_deref() != Ok("0")).then(|| Routed::of(demo, board));
        let (routed, after) = routed.unzip();
        let file = demo.save(after.as_ref().unwrap_or(board), who);
        let count = |kinds: &[&str]| faults_of(&file, kinds).into_iter().map(|(_, count)| count).sum();
        let measures = measure(&rules, &[]).expect("figures");
        Self {
            name: demo.name.clone(),
            who,
            parts: board.footprints.len(),
            layers: board.copper().count(),
            seconds,
            spread: Spread::of(&rules),
            needs: Needs::of(board, schematic),
            estimated: (to_mm(measures.wire_length), measures.crossings, measures.crowding),
            overlaps: count(&OVERLAPS),
            errors: count(&ERRORS),
            routed,
        }
    }
}

impl Needs {
    fn of(board: &Board, schematic: &Schematic) -> Self {
        let judged = judge(board, &needs_of(board, schematic));
        let mean = |all: Vec<f64>| all.iter().sum::<f64>() / all.len().max(1) as f64 * 1e-6;
        let near = judged.iter().filter_map(|one| match one.measured {
            Measured::Gap(gap) => Some(gap),
            _ => None,
        });
        let loops = judged.iter().filter_map(|one| match one.measured {
            Measured::Loop { length, .. } => Some(length),
            _ => None,
        });
        Self {
            met: judged.iter().filter(|one| one.met == Some(true)).count(),
            with_limit: judged.iter().filter(|one| one.met.is_some()).count(),
            near: mean(near.collect()),
            loops: mean(loops.collect()),
        }
    }
}

impl fmt::Display for Figures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            name,
            who,
            parts,
            layers,
            seconds,
            spread,
            needs,
            ..
        } = self;
        write!(f, "{name}\t{who}\t{parts}\t{layers}\t{seconds:.0}\t{spread}")?;
        write!(
            f,
            "\t{}/{}\t{:.1}\t{:.1}",
            needs.met, needs.with_limit, needs.near, needs.loops
        )?;
        let (length, crossings, crowding) = self.estimated;
        write!(
            f,
            "\t{length:.0}\t{crossings}\t{crowding:.2}\t{}\t{}",
            self.overlaps, self.errors
        )?;
        self.routed.iter().try_for_each(|routed| write!(f, "\t{routed}"))
    }
}

/// The board without the areas that cover less than a third of it.
pub fn only_large_areas(board: &Board) -> Board {
    let mut board = board.clone();
    let whole = Rect::around(BoardEdge::new(&board).sides().map(|side| side.0));
    let least = (whole.max.x - whole.min.x) as f64 * (whole.max.y - whole.min.y) as f64 / 3.0;
    Arc::make_mut(&mut board.zones).retain(|zone| {
        zone.keepout.is_some()
            || zone
                .outline
                .first()
                .is_some_and(|ring| twice_area(ring).abs() / 2.0 >= least)
    });
    board
}
