//! Loops whose inductance is known: on paper, from a second solver, and measured.

use std::f64::consts::PI;

use ecad_model::{Point, Rect};
use i_overlay::core::fill_rule::FillRule;

use super::currents::Currents;
use super::induction::{Grid, Induction};
use super::moment::length;
use super::network::{Barrel, End, Network, Seat, Sheet};
use super::sheets::Frame;
use super::spreading::spread;
use crate::control::Control;
use crate::copper::Outlines;
use crate::small_boards::slab;

const MU_0: f64 = 4e-7 * PI;

/// Copper with a plate that closes a gap in it, so near above that it is as good as in it.
pub(super) struct Drawn {
    /// Depths in millimetres, the plate's first.
    depths: Vec<f64>,
    sheets: Vec<Sheet>,
    barrels: Vec<Barrel>,
    seats: Vec<Seat>,
    area: [f64; 4],
    /// Metres from the copper to the plate.
    above: f64,
}

/// Metres between copper and a plate that is as good as in it.
pub(super) const TOUCHING: f64 = 1e-5;

impl Drawn {
    /// The plate is the first sheet.
    pub(super) fn new(depths: &[f64], plate: Vec<Point>, area: [f64; 4], above: f64) -> Self {
        let mut all = vec![depths[0] - above * 1e3];
        all.extend(depths);
        Self {
            depths: all,
            sheets: vec![Sheet {
                level: 0,
                outlines: vec![plate],
            }],
            barrels: vec![],
            seats: vec![],
            area,
            above,
        }
    }

    pub(super) fn copper(&mut self, level: usize, outlines: Outlines) -> usize {
        self.sheets.push(Sheet {
            level: level + 1,
            outlines,
        });
        self.sheets.len() - 1
    }

    pub(super) fn seat(&mut self, sheet: usize, pad: Vec<Point>, end: End) {
        self.seats.push(Seat {
            sheets: [0, sheet],
            pad: vec![pad],
            part: 0,
            end,
        });
    }

    pub(super) fn bar(&mut self, x: f64, y: f64, radius: f64, sheets: [usize; 2]) {
        self.barrels.push(Barrel {
            at: [x * 1e6, y * 1e6],
            radius: radius * 1e-3,
            sheets: sheets.into(),
        });
    }

    /// Nanohenries, with squares of this many millimetres.
    fn nanohenries(&self, side: f64) -> f64 {
        self.solved(side).0
    }

    /// The area it radiates with in square millimetres, with squares of this many millimetres.
    pub(super) fn area(&self, side: f64) -> f64 {
        length(self.solved(side).1.moment()) * 1e6
    }

    /// Nanohenries and the current, with squares of this many millimetres.
    pub(super) fn solved(&self, side: f64) -> (f64, Currents) {
        let [x0, y0, x1, y1] = self.area;
        let area = Rect::around([Point::mm(x0, y0), Point::mm(x1, y1)]);
        let count = [x1 - x0, y1 - y0].map(|v| (v / side).round() as usize);
        let grid = Grid {
            columns: count[0],
            rows: count[1],
            side: side * 1e-3,
            depths: self.depths.iter().map(|d| d * 1e-3).collect(),
        };
        let frame = Frame {
            corner: [area.min.x as f64, area.min.y as f64],
            side: side * 1e6,
            count,
        };
        let network = Network::new(&grid, &frame, &self.sheets, &self.barrels, &self.seats, self.above);
        let mut induction = Induction::new(grid.clone(), self.above);
        let found = spread(
            &network,
            &mut induction,
            &grid,
            &self.sheets,
            &self.seats,
            &Control::default(),
        );
        let found = found.unwrap().unwrap();
        let sheets = (&self.sheets[..], &self.seats[..], &self.barrels[..]);
        let currents = Currents::new(&network, sheets, &grid, &frame, &found.currents);
        (found.henries * 1e9, currents)
    }
}

/// A strip bent to a rectangle, against the textbook formula for a rectangle of round wire (F. W. Grover, "Inductance
/// Calculations", 1946, chapter 8, with the current in the skin). A thin strip is worth a wire of a quarter of its width.
#[test]
fn a_rectangle_of_strip_has_the_inductance_of_the_formula() {
    let (long, wide, strip) = (20.0f64, 10.0f64, 0.4);
    let half = strip / 2.0;
    let mut drawn = Drawn::new(&[0.0], slab(9.0, -half, 11.0, half), [-1.0, -1.0, 21.0, 11.0], TOUCHING);
    // A cut of 0.8 mm in the upper side, which the plate closes.
    let ring = vec![
        Point::mm(10.4, -half),
        Point::mm(long + half, -half),
        Point::mm(long + half, wide + half),
        Point::mm(-half, wide + half),
        Point::mm(-half, -half),
        Point::mm(9.6, -half),
        Point::mm(9.6, half),
        Point::mm(half, half),
        Point::mm(half, wide - half),
        Point::mm(long - half, wide - half),
        Point::mm(long - half, half),
        Point::mm(10.4, half),
    ];
    let copper = drawn.copper(0, vec![ring]);
    drawn.seat(copper, slab(9.0, -half, 9.6, half), End::Enters);
    drawn.seat(copper, slab(10.4, -half, 11.0, half), End::Driven);
    let (a, b, r) = (long * 1e-3, wide * 1e-3, strip * 1e-3 / 4.0);
    let d = a.hypot(b);
    let formula = MU_0 / PI
        * (a * (2.0 * a / r).ln() + b * (2.0 * b / r).ln() - a * (a / b).asinh() - b * (b / a).asinh() + 2.0 * d
            - 2.0 * (a + b));
    let formula = formula * 1e9;
    let off = [0.2, 0.1].map(|side| drawn.nanohenries(side) / formula - 1.0);
    // Squares half as wide leave half the error.
    assert!(
        (0.02..0.03).contains(&off[0]) && (0.008..0.014).contains(&off[1]),
        "{formula} nH, off by {off:?}"
    );
}

/// The inductance of a strip over a wide plane, in henries per metre: E. Hammerstad and O. Jensen, "Accurate models for
/// microstrip computer-aided design", IEEE MTT-S 1980, equations 1 and 2, right to 0.03 % by their own account.
fn over_a_plane(width: f64, height: f64) -> f64 {
    let u = width / height;
    let f = 6.0 + (2.0 * PI - 6.0) * (-(30.666 / u).powf(0.7528)).exp();
    let ohms = 376.730 / (2.0 * PI) * (f / u + (1.0 + 4.0 / (u * u)).sqrt()).ln();
    ohms / 299_792_458.0
}

/// A strip over a plane, joined to it at both ends. The ends are the same for two lengths, so what the longer one has
/// more is that of the strip alone.
fn strip_over_plane(width: f64, height: f64, side: f64) -> f64 {
    let half = width / 2.0;
    let of = |length: f64| {
        let room = 6.0 * height + width;
        let mut drawn = Drawn::new(
            &[0.0, height],
            slab(4.0, -half, 6.0, half),
            [-room, -room, length + room, room],
            TOUCHING,
        );
        let cut = [slab(-half, -half, 4.6, half), slab(5.4, -half, length + half, half)];
        let strip = drawn.copper(0, cut.into());
        let plane = drawn.copper(1, vec![slab(-room, -room, length + room, room)]);
        drawn.seat(strip, slab(4.0, -half, 4.6, half), End::Enters);
        drawn.seat(strip, slab(5.4, -half, 6.0, half), End::Driven);
        drawn.bar(0.0, 0.0, 0.15, [strip, plane]);
        drawn.bar(length, 0.0, 0.15, [strip, plane]);
        drawn.nanohenries(side)
    };
    (of(20.0) - of(10.0)) / 10.0
}

#[test]
fn a_strip_over_a_plane_has_the_inductance_of_the_formula() {
    for (width, height) in [(1.0, 0.2), (1.0, 0.5), (0.4, 1.5), (4.0, 1.5)] {
        let formula = over_a_plane(width, height) * 1e6;
        let found = strip_over_plane(width, height, 0.1);
        let off = found / formula - 1.0;
        assert!(
            off.abs() < 0.025,
            "{width} mm wide, {height} mm above: {found} against {formula} nH/mm"
        );
    }
}

/// J. Fan and others, "Quantifying decoupling capacitor location", IEEE EMC Symposium 2000, table 1: a probe and a post
/// between two plates of 165 by 110 mm, 60 mil apart, measured with an impedance analyser. How thick the post is isn't
/// said, and 0.5 mm fits, so only what the distance changes is a check.
#[test]
#[ignore = "slow"]
fn a_post_between_plates_has_the_measured_inductance() {
    let loop_of = |mutual: f64| 1.80 + 1.59 - 2.0 * mutual;
    for (apart, measured) in [
        (2.5, loop_of(0.997)),
        (10.0, loop_of(0.522)),
        (25.0, loop_of(0.162)),
        (50.0, loop_of(0.0)),
    ] {
        let found = post_between_plates(apart);
        assert!(
            (found / measured - 1.0).abs() < 0.07,
            "{apart} mm: {found} against {measured} nH"
        );
    }
}

fn post_between_plates(apart: f64) -> f64 {
    let x = 110.0 - apart;
    let plate = slab(x - 2.0, 53.0, x + 1.0, 57.0);
    let mut drawn = Drawn::new(&[0.0, 1.524], plate, [0.0, 0.0, 165.0, 110.0], TOUCHING);
    let mut hole = slab(x - 1.0, 54.0, x + 1.0, 56.0);
    hole.reverse();
    let whole = slab(0.0, 0.0, 165.0, 110.0);
    let island = slab(x - 0.75, 54.25, x + 0.75, 55.75);
    let upper = drawn.copper(0, vec![whole.clone(), hole]);
    let probe = drawn.copper(0, vec![island.clone()]);
    let lower = drawn.copper(1, vec![whole]);
    drawn.seat(upper, slab(x - 2.0, 53.0, x - 1.0, 57.0), End::Enters);
    drawn.seat(probe, island, End::Driven);
    drawn.bar(x, 55.0, 0.25, [probe, lower]);
    drawn.bar(110.0, 55.0, 0.25, [upper, lower]);
    drawn.nanohenries(0.5)
}

/// A pair of pads for a capacitor, in millimetres from the middle between them.
struct Pads {
    nanohenries: f64,
    /// Where the vias of one pad are.
    vias: &'static [[f64; 2]],
    /// The width and length of what leads to a via with a pad of its own.
    neck: Option<[f64; 2]>,
}

/// H. Shi and others, "An experimental procedure for characterizing interconnects to the DC power bus on a multilayer
/// printed circuit board", IEEE Trans. EMC 39, 1997, table 1: pads for capacitors on a board of ten layers, shorted by a
/// wide copper strip and measured with an impedance analyser. The sizes are those of figure 2. Vias and tracks have none
/// there and are measured in the drawing.
///
/// Our planes are held together everywhere and the strip lies flat, which leaves out some tenths of a nanohenry that all
/// of them have. What one layout has more than the next is what a comparison needs, and that is checked.
#[test]
#[ignore = "slow"]
fn pads_over_planes_differ_as_measured() {
    let cases = [
        (1.44, &[[3.25, -0.795], [3.25, 0.795]][..], None),
        (2.15, &[[4.5, 0.0]], Some([1.19, 0.0])),
        (7.13, &[[9.02, 0.0]], Some([0.18, 4.45])),
        (15.6, &[[16.77, 0.0]], Some([0.18, 12.2])),
    ];
    let all = cases.map(|(nanohenries, vias, neck)| Pads {
        nanohenries,
        vias,
        neck,
    });
    let found = all.each_ref().map(pads_over_planes);
    for (pads, found) in all.iter().zip(found) {
        let short = pads.nanohenries - found;
        assert!((0.3..0.55).contains(&short), "{found} against {} nH", pads.nanohenries);
    }
    for (pads, found) in all.windows(2).zip(found.windows(2)) {
        let (more, measured) = (found[1] - found[0], pads[1].nanohenries - pads[0].nanohenries);
        assert!((more - measured).abs() < 0.15, "{more} against {measured} nH more");
    }
}

fn pads_over_planes(pads: &Pads) -> f64 {
    let (inner, outer, half) = (0.795, 3.975, 1.39);
    let (x, y) = (pads.vias[0][0] + 8.0, 10.0);
    let whole = slab(-x, -y, x, y);
    let depths = [0.0, 0.508, 0.762, 1.524, 1.778];
    let mut drawn = Drawn::new(&depths, slab(-outer, -half, outer, half), [-x, -y, x, y], 1e-4);
    // Ground is on the outer two planes, and the supply on the inner two.
    let planes = [1, 2, 3, 4].map(|level| drawn.copper(level, vec![whole.clone()]));
    for (way, joined, end) in [(-1.0, [0, 3], End::Enters), (1.0, [1, 2], End::Leaves)] {
        let slab = |x0: f64, y: f64, x1: f64| slab((way * x0).min(way * x1), -y, (way * x0).max(way * x1), y);
        let mut rings = vec![slab(inner, half, outer)];
        if let Some([width, long]) = pads.neck {
            rings.push(slab(outer - 0.1, width / 2.0, outer + long + 0.1));
            rings.push(slab(outer + long, 0.595, outer + long + 1.19));
        }
        let pad = drawn.copper(0, crate::copper::join(&rings, FillRule::NonZero));
        for &[u, v] in pads.vias {
            let [first, second] = joined.map(|plane| planes[plane]);
            drawn.bar(way * u, v, 0.34, [pad, first]);
            drawn.bar(way * u, v, 0.34, [first, second]);
        }
        drawn.seat(pad, slab(inner, half, outer), end);
    }
    for sheets in [[planes[0], planes[1]], [planes[3], planes[2]]] {
        drawn.seats.push(Seat {
            sheets,
            pad: vec![whole.clone()],
            part: 1,
            end: End::Driven,
        });
    }
    drawn.nanohenries(0.2)
}
