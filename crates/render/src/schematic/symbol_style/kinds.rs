//! The symbols that have two styles.
//!
//! The bodies are plain geometry of our own, on the sizes and pin places that KiCad's symbols have. Of what such a
//! symbol has beside its body there is only enough here to know it by: how much there is, and where.

use std::sync::LazyLock;

use ecad_model::*;

use super::{
    matching::TOLERANCE,
    strokes::{Stroke, bow, link, path, ring, side_bow, upright, zigzag},
};

/// A symbol that has a European and an American style.
#[derive(Clone)]
pub(super) struct Kind {
    /// What its reference may begin with. A box between two pins can be a fuse or a coil as well.
    pub letters: &'static str,
    pub pins: Vec<Pin>,
    pub marks: Marks,
    /// The European body and the American one.
    pub bodies: [Vec<Stroke>; 2],
}

#[derive(Clone)]
pub(super) struct Pin {
    at: Point,
    /// As in [`PinDef::angle`].
    pub angle: f64,
    /// How far it goes to reach the body in each style.
    pub lengths: [Nm; 2],
}

impl Pin {
    pub(super) fn new(at: Point, angle: f64, lengths: [Nm; 2]) -> Self {
        let angle = angle.rem_euclid(360.0);
        Self { at, angle, lengths }
    }

    pub(super) fn is(&self, pin: &PinDef) -> bool {
        self.at.distance(pin.at) <= TOLERANCE && self.angle == pin.angle.rem_euclid(360.0)
    }
}

/// What a symbol has beside its body, which stays as it is.
#[derive(Clone, Copy, Debug)]
pub(super) struct Marks {
    pub lines: usize,
    pub arcs: usize,
    pub circles: usize,
    pub texts: usize,
    pub area: Rect,
}

impl Marks {
    pub(super) const NONE: Self = Self {
        lines: 0,
        arcs: 0,
        circles: 0,
        texts: 0,
        area: Rect::EMPTY,
    };

    fn lines(lines: usize, from: (f64, f64), to: (f64, f64)) -> Self {
        let area = Rect::around([from, to].map(|(x, y)| Point::mm(x, y)));
        Self {
            lines,
            area,
            ..Self::NONE
        }
    }
}

pub(super) static KINDS: LazyLock<Vec<Kind>> = LazyLock::new(|| {
    let mut all = resistors();
    all.extend((3..=13).map(network));
    all.extend(capacitors());
    all.extend(capacitors_in_series());
    all.extend((1..=3).map(breaker));
    all
});

fn pin(x: f64, y: f64, angle: f64, lengths: [f64; 2]) -> Pin {
    Pin::new(Point::mm(x, y), angle, lengths.map(mm))
}

/// Pins above and below the body, at the same distance.
fn ends(y: f64, top: [f64; 2], foot: [f64; 2]) -> Vec<Pin> {
    vec![pin(0.0, -y, 270.0, top), pin(0.0, y, 90.0, foot)]
}

fn resistors() -> Vec<Kind> {
    let usual = |letters, marks| Kind {
        letters,
        pins: ends(3.81, [1.27; 2], [1.27; 2]),
        marks,
        bodies: [
            vec![upright(0.0, 1.016, (-2.54, 2.54), false).wide(0.254)],
            vec![zigzag(0.0, 1.016, 6, [-2.54, -2.286, 2.286, 2.54])],
        ],
    };
    let mut all = vec![
        usual("R", Marks::NONE),
        // One that varies, with an arrow through it.
        usual("RVP", Marks::lines(4, (-2.032, 2.032), (2.54, -2.54))),
        // A varistor.
        usual(
            "RVM",
            Marks {
                texts: 1,
                ..Marks::lines(2, (-1.905, -2.54), (1.905, 1.27))
            },
        ),
    ];
    // Both kinds of thermistor. Which one it is, the arrows beside it tell.
    let heat = Marks {
        arcs: 7,
        ..Marks::lines(14, (-3.175, -3.048), (1.778, 3.683))
    };
    all.push(usual("RTNP", heat));
    let wiper = |marks| {
        let mut kind = usual("RVP", marks);
        kind.pins.push(pin(3.81, 0.0, 180.0, [1.27; 2]));
        kind
    };
    let arrow = Marks::lines(4, (1.143, -0.508), (2.54, 0.508));
    let bar = Marks::lines(2, (1.524, -0.762), (2.54, 0.762));
    all.push(wiper(arrow));
    all.push(wiper(bar));
    let mut shunt = usual("R", Marks::lines(2, (0.0, -2.54), (1.27, 2.54)));
    shunt.pins = ends(5.08, [2.54; 2], [2.54; 2]);
    shunt.pins.extend([-2.54, 2.54].map(|y| pin(2.54, y, 180.0, [1.27; 2])));
    all.push(shunt);
    all.push(Kind {
        letters: "R",
        pins: ends(2.54, [0.762, 1.016], [0.762, 1.016]),
        marks: Marks::NONE,
        bodies: [
            vec![upright(0.0, 0.762, (-1.778, 1.778), false).wide(0.2032)],
            vec![zigzag(0.0, 1.016, 4, [-1.524, -1.524, 1.524, 1.524])],
        ],
    });
    all
}

/// Resistors side by side that share the pin at their top left.
fn network(count: usize) -> Kind {
    let first = -2.54 * (count / 2) as f64;
    let all: Vec<f64> = (0..count).map(|i| first + 2.54 * i as f64).collect();
    let last = all[count - 1];
    let mut pins = vec![pin(first, -5.08, 270.0, [2.54; 2])];
    pins.extend(all.iter().map(|&x| pin(x, 5.08, 90.0, [1.27; 2])));
    let shared = path(&[(first, -2.286), (last, -2.286)]);
    let (mut boxes, mut zigzags) = (vec![shared.clone()], vec![shared]);
    for x in all {
        boxes.push(path(&[(x, -2.286), (x, -1.524)]));
        boxes.push(upright(x, 0.762, (-1.524, 2.54), false).wide(0.254));
        boxes.push(path(&[(x, 2.54), (x, 3.81)]));
        zigzags.push(zigzag(x, 0.762, 6, [-2.286, -1.524, 2.54, 3.81]));
    }
    Kind {
        letters: "R",
        pins,
        marks: Marks {
            circles: count - 1,
            ..Marks::lines(4, (first - 1.27, -3.175), (last + 1.27, 3.175))
        },
        bodies: [boxes, zigzags],
    }
}

fn plus(x: f64, y: f64, arm: f64) -> [Stroke; 2] {
    [path(&[(x - arm, y), (x + arm, y)]), path(&[(x, y - arm), (x, y + arm)])]
}

/// The flat plate at the top and the bent one below it. `y` is the middle of the symbol.
fn bent_plates(y: f64) -> Vec<Stroke> {
    let flat = path(&[(-2.032, y - 0.762), (2.032, y - 0.762)]);
    vec![flat.wide(0.508), bow(0.0, y + 0.5572, y + 1.27, 2.032).wide(0.508)]
}

fn small_bent_plates(y: f64) -> Vec<Stroke> {
    let flat = path(&[(-1.524, y - 0.508), (1.524, y - 0.508)]);
    vec![flat.wide(0.3048), bow(0.0, y + 0.3734, y + 0.762, 1.524).wide(0.3048)]
}

/// Two thick plates of which the lower is filled, with their middles at these heights.
fn thick_plates(half: f64, thickness: f64, [top, foot]: [f64; 2]) -> Vec<Stroke> {
    let plate = |y: f64, filled| upright(0.0, half, (y - thickness / 2.0, y + thickness / 2.0), filled);
    vec![plate(top, false), plate(foot, true)]
}

fn capacitor(pins: Vec<Pin>, bodies: [Vec<Stroke>; 2]) -> Kind {
    Kind {
        letters: "C",
        pins,
        marks: Marks::NONE,
        bodies,
    }
}

fn capacitors() -> Vec<Kind> {
    let flat = |half: f64, y: f64, width| [-y, y].map(|y| path(&[(-half, y), (half, y)]).wide(width)).to_vec();
    let (sign, small_sign) = (plus(-1.27, -2.286, 0.508), plus(-1.016, -1.524, 0.254));
    let with = |plates: Vec<Stroke>, sign: &[Stroke; 2]| [&plates[..], sign].concat();
    vec![
        capacitor(
            ends(3.81, [2.794; 2], [2.794, 3.302]),
            [flat(2.032, 0.762, 0.508), bent_plates(0.0)],
        ),
        capacitor(
            ends(2.54, [2.032; 2], [2.032; 2]),
            [flat(1.524, 0.508, 0.3048), small_bent_plates(0.0)],
        ),
        capacitor(
            ends(3.81, [2.794; 2], [2.794, 3.302]),
            [
                with(thick_plates(2.286, 0.508, [-0.762, 0.762]), &sign),
                with(bent_plates(0.0), &sign),
            ],
        ),
        capacitor(
            ends(2.54, [1.8542, 2.032], [1.8542, 2.032]),
            [
                with(thick_plates(1.524, 0.381, [-0.4953, 0.4953]), &small_sign),
                with(small_bent_plates(0.0), &small_sign),
            ],
        ),
    ]
}

/// Two of them on top of each other in one part, with a pin between.
fn capacitors_in_series() -> Vec<Kind> {
    let line = |from, to| path(&[(0.0, from), (0.0, to)]);
    let pins = |y| {
        let mut all = ends(y, [2.54; 2], [2.54; 2]);
        all.push(pin(2.54, 0.0, 180.0, [2.54; 2]));
        all
    };
    let kind = |y, bodies| Kind {
        marks: Marks {
            circles: 1,
            area: Rect::around([Point::ZERO]).grown(mm(0.254)),
            ..Marks::NONE
        },
        ..capacitor(pins(y), bodies)
    };
    let outer = [line(-5.08, -4.826), line(4.572, 5.08)];
    let signs = [plus(-1.27, -6.096, 0.508), plus(-1.27, 1.524, 0.508)].concat();
    let thick = |top, foot| thick_plates(2.286, 0.508, [top, foot]);
    let small = |top, foot| thick_plates(1.524, 0.381, [top, foot]);
    let small_signs = |top, foot| [plus(-1.016, top, 0.254), plus(-1.016, foot, 0.254)].concat();
    vec![
        kind(
            7.62,
            [
                [
                    &thick(-4.572, -3.048)[..],
                    &thick(2.921, 4.445),
                    &signs,
                    &outer,
                    &[line(-2.794, 2.667)],
                ]
                .concat(),
                [
                    &bent_plates(-3.81)[..],
                    &bent_plates(3.81),
                    &signs,
                    &outer,
                    &[line(-3.048, 2.794)],
                ]
                .concat(),
            ],
        ),
        kind(
            5.08,
            [
                [
                    &small(-2.2733, -1.2827)[..],
                    &small(1.2319, 2.2225),
                    &small_signs(-3.302, 0.2032),
                    &[line(-1.016, 1.016)],
                ]
                .concat(),
                [
                    &small_bent_plates(-2.032)[..],
                    &small_bent_plates(2.032),
                    &small_signs(-3.556, 0.508),
                    &[line(-1.524, 1.524)],
                ]
                .concat(),
            ],
        ),
    ]
}

/// A circuit breaker whose poles open together.
fn breaker(poles: usize) -> Kind {
    let first = -2.54 * (poles - 1) as f64;
    let last = -first;
    let (mut pins, mut bodies) = (vec![], [vec![], vec![]]);
    for x in (0..poles).map(|i| first + 5.08 * i as f64) {
        pins.push(pin(x, -7.62, 270.0, [2.54; 2]));
        pins.push(pin(x, 7.62, 90.0, [2.54; 2]));
        bodies[0].extend([
            path(&[(x, -5.08), (x, -3.81)]),
            path(&[(x - 0.635, -4.445), (x + 0.635, -3.175)]),
            path(&[(x + 0.635, -4.445), (x - 0.635, -3.175)]),
            path(&[(x - 2.54, -3.81), (x, 3.81), (x, 5.08)]),
        ]);
        bodies[1].extend([
            side_bow(x + 1.905, x + 2.8044, 3.81),
            ring(x, -4.445, 0.635),
            ring(x, 4.445, 0.635),
        ]);
    }
    if poles > 1 {
        bodies[0].push(link(0.0, first - 1.27, last - 1.27));
        bodies[1].push(link(0.0, first + 2.794, last + 2.794));
    }
    Kind {
        letters: "CQFSK",
        pins,
        marks: Marks::NONE,
        bodies,
    }
}
