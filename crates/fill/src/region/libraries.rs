//! Why Clipper2: the same work done by it and by `i_overlay`, on the copper of the largest boards.
//!
//! On `jetson-agx-thor-baseboard` and `vme-wren` together, on one busy core of an M4 Pro: Clipper2 took
//! 2.4 s and `i_overlay` 6.8 s. Shrunk by 99 µm, Clipper2 never came nearer than 98.9993 µm to the
//! old edge and `i_overlay` came within 97.2 µm, because it has no join between a bevel and a miter.
//! Both lose no area (5e-10 of the whole) and agree with each other to 3e-5 of it, and Clipper2
//! gives a third fewer points. It is also what KiCad uses.
//!
//! `RAYON_NUM_THREADS=1 cargo test -p ecad-fill --release -- --ignored --nocapture libraries`

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ecad_kicad::load_board;
use ecad_model::{Board, LayerId, Nm, Point, TrackShape};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::Overlay;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::{IntLineJoin, IntOutlineStyle};

use super::locate::distance_to_line;
use super::{Corner, Region, turned_out};
use crate::outline::{BoxShape, Ring, TOLERANCE, circle, grown_box, line_stroke, segments};

const GAP: Nm = 200_000;
const HALF_WIDTH: Nm = 99_000;

/// Every track, via and pad on a layer, grown by a clearance.
fn obstacles(board: &Board, layer: LayerId) -> Vec<Ring> {
    let tracks = board.tracks.iter().filter(|t| t.layer == layer).map(|t| {
        let (a, b) = match t.shape {
            TrackShape::Line { start, end } => (start, end),
            TrackShape::Arc(arc) => (arc.start, arc.end),
        };
        line_stroke(a, b, (t.width / 2 + GAP) as f64, 0)
    });
    let vias = board.vias.iter().filter(|v| v.pads.contains(layer));
    let vias = vias.map(|v| circle(v.at, (v.size / 2 + GAP) as f64, 0));
    let pads = board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p)));
    let pads = pads.filter(|(_, p)| p.layers.contains(layer)).map(|(f, p)| {
        let shape = BoxShape {
            size: p.size,
            radius: 0,
            cuts: [0; 4],
        };
        let ring = grown_box(&shape, GAP);
        ring.into_iter()
            .map(|q| (q + p.offset).rotated(p.angle) + f.place.apply(p.at))
            .collect()
    });
    turned_out(tracks.chain(vias).chain(pads))
}

type Shapes = Vec<Vec<Vec<IntPoint<i64>>>>;

fn to_other(rings: &[Ring]) -> Vec<Vec<IntPoint<i64>>> {
    let ring = |r: &Ring| r.iter().map(|p| IntPoint::new(p.x, p.y)).collect();
    rings.iter().map(ring).collect()
}

fn from_other(shapes: Shapes) -> Region {
    let ring = |c: Vec<IntPoint<i64>>| c.into_iter().map(|p| Point::new(p.x, p.y)).collect();
    Region {
        rings: shapes.into_iter().flatten().map(ring).collect(),
    }
}

/// The steps a fill is made of, by whichever library.
trait Library {
    const NAME: &'static str;
    fn without(a: &Region, holes: &[Ring]) -> Region;
    fn grown(a: &Region, by: Nm, corner: Corner) -> Region;
}

struct Clipper;
struct Overlays;

impl Library for Clipper {
    const NAME: &'static str = "clipper2-rust";
    fn without(a: &Region, holes: &[Ring]) -> Region {
        a.without(holes)
    }
    fn grown(a: &Region, by: Nm, corner: Corner) -> Region {
        a.grown(by, corner, TOLERANCE)
    }
}

impl Library for Overlays {
    const NAME: &'static str = "i_overlay";
    fn without(a: &Region, holes: &[Ring]) -> Region {
        let mut overlay = Overlay::from_subj_and_clip(&to_other(&a.rings), &to_other(holes));
        from_other(overlay.overlay(OverlayRule::Difference, FillRule::NonZero))
    }
    fn grown(a: &Region, by: Nm, corner: Corner) -> Region {
        let step = std::f64::consts::TAU / segments(by.abs() as f64, TOLERANCE).max(6) as f64;
        let turn = (step / std::f64::consts::TAU * 4_294_967_296.0) as u32;
        let join = match corner {
            Corner::Cut => IntLineJoin::Bevel,
            Corner::Round => IntLineJoin::Round(ArcOptions {
                max_step: Angle::from_bits(turn),
                rotation_precision: 6,
            }),
        };
        let style = IntOutlineStyle::new(by).line_join(join);
        from_other(to_other(&a.rings).outline(&style).unwrap_or_default())
    }
}

/// How far the corners of `moved` are from the edges of `from`: the nearest and the furthest.
fn spread(from: &Region, moved: &Region) -> (f64, f64) {
    let near = |p: Point| {
        let edges = from.rings.iter().flat_map(|r| {
            let next = r.iter().cycle().skip(1);
            r.iter().zip(next).map(|(&a, &b)| distance_to_line(p, a, b))
        });
        edges.fold(f64::MAX, f64::min)
    };
    // Every corner against every edge is slow, so a sample stands for the rest.
    let corners: Vec<Point> = moved.rings.iter().flatten().copied().collect();
    let step = (corners.len() / 400).max(1);
    let distances = corners.into_iter().step_by(step).map(near);
    distances.fold((f64::MAX, 0.0), |(a, b), d| (a.min(d), b.max(d)))
}

fn run<L: Library>(cases: &[(Region, Vec<Ring>)]) -> Vec<Region> {
    let mut times = [Duration::ZERO; 3];
    let mut worst = [(f64::MAX, 0.0f64); 2];
    let (mut points, mut unsplit) = (0, 0.0f64);
    let mut fills = Vec::new();
    for (whole, holes) in cases {
        let start = Instant::now();
        let cut = L::without(whole, holes);
        times[0] += start.elapsed();
        let start = Instant::now();
        let shrunk = L::grown(&cut, -HALF_WIDTH, Corner::Cut);
        times[1] += start.elapsed();
        let start = Instant::now();
        let grown = L::grown(&shrunk, HALF_WIDTH, Corner::Round);
        times[2] += start.elapsed();
        for (worst, (near, far)) in worst.iter_mut().zip([spread(&cut, &shrunk), spread(&shrunk, &grown)]) {
            *worst = (worst.0.min(near), worst.1.max(far));
        }
        // What was cut out and what is left must add up to the whole.
        let removed = whole.within(&Region::union(holes));
        unsplit = unsplit.max((whole.area() - cut.area() - removed.area()).abs() / whole.area());
        points += grown.rings.iter().map(Vec::len).sum::<usize>();
        fills.push(grown);
    }
    println!(
        "{:14} cut {:.3?}  shrink {:.3?}  grow {:.3?}  points {points}  area lost {unsplit:.1e}",
        L::NAME,
        times[0],
        times[1],
        times[2],
    );
    println!(
        "{:14} moved by {HALF_WIDTH}: inwards {:?}, outwards {:?}",
        "", worst[0], worst[1]
    );
    fills
}

#[test]
#[ignore = "needs the corpus, and is only worth reading in release"]
fn libraries() {
    let corpus = std::env::var_os("ECAD_CORPUS").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache/ecad-corpus"),
        PathBuf::from,
    );
    let demos = corpus.join("kicad/demos");
    for name in [
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
        "vme-wren/vme-wren",
    ] {
        let path = demos.join(name).with_extension("kicad_pcb");
        let board = load_board(&path).unwrap().board;
        let mut cases = Vec::new();
        for layer in board.copper() {
            let zones = board
                .zones
                .iter()
                .filter(|z| z.layers.contains(layer) && z.keepout.is_none());
            let whole = Region::union(&turned_out(zones.flat_map(|z| z.outline.iter().take(1).cloned())));
            cases.push((whole, obstacles(&board, layer)));
        }
        println!("{name}: {} obstacles", cases.iter().map(|c| c.1.len()).sum::<usize>());
        let (a, b) = (run::<Clipper>(&cases), run::<Overlays>(&cases));
        let differ = a
            .iter()
            .zip(&b)
            .map(|(a, b)| a.without(&b.rings).area() + b.without(&a.rings).area());
        let total: f64 = a.iter().map(Region::area).sum();
        println!("they differ by {:.1e} of the area\n", differ.sum::<f64>() / total);
    }
}
