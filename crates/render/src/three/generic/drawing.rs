//! What a footprint draws of a part on the fabrication layer beside its outline: a shaft, a button, a window.

use ecad_model::{Footprint, Layer, LayerKind, ShapeKind, to_mm};

use super::{
    pads::{drawn, points},
    prism::turned,
    turn::Turn,
};

/// Lines closer together than this meet, in millimetres.
const NEAR: f64 = 0.05;
/// More lines than this are artwork, not a part's body.
const MOST: usize = 400;

/// In millimetres as the package sees them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Drawing {
    /// The middle and the radius of each, the largest first.
    pub circles: Vec<([f64; 2], f64)>,
    /// What closed lines go round, the largest first.
    pub loops: Vec<Vec<[f64; 2]>>,
    /// The body cut across where its width changes, from front to back.
    pub steps: Vec<Step>,
}

/// A part of a body with one width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub x: [f64; 2],
    pub y: [f64; 2],
}

impl Step {
    pub fn wide(&self) -> f64 {
        self.x[1] - self.x[0]
    }
}

type Line = [[f64; 2]; 2];

impl Drawing {
    pub fn new(footprint: &Footprint, layers: &[Layer], turn: Turn, centre: [f64; 2]) -> Self {
        let place = |[x, y]: [f64; 2]| turn.back([x - centre[0], y - centre[1]]);
        let (mut circles, mut lines): (Vec<_>, Vec<Line>) = (vec![], vec![]);
        for shape in drawn(footprint, layers, LayerKind::Fab) {
            let corners: Vec<[f64; 2]> = points(footprint, shape).into_iter().map(place).collect();
            match (&shape.kind, &corners[..]) {
                (ShapeKind::Circle { radius, .. }, [a, b]) => {
                    circles.push(([0, 1].map(|i| (a[i] + b[i]) / 2.0), to_mm(*radius)));
                }
                (kind, corners) => {
                    lines.extend(corners.windows(2).map(|p| [p[0], p[1]]));
                    if let (ShapeKind::Polygon(_) | ShapeKind::Rect { .. }, [first, .., last]) = (kind, corners) {
                        lines.push([*last, *first]);
                    }
                }
            }
        }
        lines.truncate(MOST);
        let mut loops = closed(&lines);
        loops.sort_by(|a, b| turned(b).abs().total_cmp(&turned(a).abs()));
        circles.sort_by(|a, b| b.1.total_cmp(&a.1));
        let steps = steps(&lines);
        Self { circles, loops, steps }
    }

    /// The rectangles among the closed lines, as `[min, max]`.
    pub fn boxes(&self) -> impl Iterator<Item = [[f64; 2]; 2]> + '_ {
        self.loops.iter().filter_map(|ring| {
            let [min, max] = around(ring);
            let on_edge = |p: &[f64; 2]| (0..2).all(|i| (p[i] - min[i]).abs() < NEAR || (p[i] - max[i]).abs() < NEAR);
            (ring.len() == 4 && ring.iter().all(on_edge)).then_some([min, max])
        })
    }

    /// The largest rectangle inside a body of `size`, such as a window or a slot.
    pub fn window(&self, size: [f64; 2]) -> Option<[[f64; 2]; 2]> {
        let inside = |[min, max]: &[[f64; 2]; 2]| {
            (0..2).all(|i| min[i] > -size[i] / 2.0 + NEAR && max[i] < size[i] / 2.0 - NEAR)
        };
        self.boxes().find(inside)
    }
}

/// The box around a ring.
pub(super) fn around(ring: &[[f64; 2]]) -> [[f64; 2]; 2] {
    ring.iter().fold([[f64::MAX; 2], [f64::MIN; 2]], |[min, max], p| {
        [[0, 1].map(|i| min[i].min(p[i])), [0, 1].map(|i| max[i].max(p[i]))]
    })
}

/// The rings that lines make: from the end of each, the way with the fewest lines back to its start.
fn closed(lines: &[Line]) -> Vec<Vec<[f64; 2]>> {
    let near = |p: [f64; 2], q: [f64; 2]| (0..2).all(|i| (p[i] - q[i]).abs() < NEAR);
    let mut corners: Vec<[f64; 2]> = vec![];
    let mut corner = |p: [f64; 2]| {
        corners.iter().position(|q| near(p, *q)).unwrap_or_else(|| {
            corners.push(p);
            corners.len() - 1
        })
    };
    let mut left: Vec<[usize; 2]> = lines.iter().map(|line| line.map(&mut corner)).collect();
    left.retain(|[a, b]| a != b);
    let mut rings = vec![];
    while let Some([start, end]) = left.pop() {
        let Some(way) = way_back(&left, start, end) else {
            continue;
        };
        left.retain(|line| !way.windows(2).any(|p| *line == [p[0], p[1]] || *line == [p[1], p[0]]));
        let ring: Vec<[f64; 2]> = way.iter().map(|i| corners[*i]).collect();
        // Corners in the middle of a straight side say nothing.
        let bends = |i: usize| {
            let (before, after) = ((i + ring.len() - 1) % ring.len(), (i + 1) % ring.len());
            turned(&[ring[before], ring[i], ring[after]]).abs() > 1e-6
        };
        let ring: Vec<_> = (0..ring.len()).filter(|i| bends(*i)).map(|i| ring[i]).collect();
        if ring.len() > 2 {
            rings.push(ring);
        }
    }
    rings
}

/// The corners from `end` to `start` along the fewest lines.
fn way_back(lines: &[[usize; 2]], start: usize, end: usize) -> Option<Vec<usize>> {
    // Each corner reached, and where in this list the one before it is.
    let mut reached = vec![(end, 0)];
    let mut at = 0;
    while let Some(&(from, _)) = reached.get(at) {
        if from == start {
            let mut way = vec![start];
            while at > 0 {
                at = reached[at].1;
                way.push(reached[at].0);
            }
            way.reverse();
            return Some(way);
        }
        for [a, b] in lines {
            let next = if *a == from {
                *b
            } else if *b == from {
                *a
            } else {
                continue;
            };
            if !reached.iter().any(|(corner, _)| *corner == next) {
                reached.push((next, at));
            }
        }
        at += 1;
    }
    None
}

/// The width of what the lines enclose, from each place along y where a line ends to the next.
fn steps(lines: &[Line]) -> Vec<Step> {
    let mut ends: Vec<f64> = lines.iter().flatten().map(|p| p[1]).collect();
    ends.sort_by(f64::total_cmp);
    ends.dedup_by(|a, b| (*a - *b).abs() < NEAR);
    let mut steps: Vec<Step> = vec![];
    for pair in ends.windows(2) {
        let middle = (pair[0] + pair[1]) / 2.0;
        let crossed = lines.iter().filter_map(|[a, b]| {
            let part = (middle - a[1]) / (b[1] - a[1]);
            (0.0..=1.0).contains(&part).then(|| a[0] + (b[0] - a[0]) * part)
        });
        let x = crossed.fold([f64::MAX, f64::MIN], |[low, high], x| [low.min(x), high.max(x)]);
        if x[1] - x[0] < NEAR {
            continue;
        }
        match steps.last_mut() {
            Some(last) if (0..2).all(|i| (last.x[i] - x[i]).abs() < NEAR) => last.y[1] = pair[1],
            _ => steps.push(Step {
                x,
                y: [pair[0], pair[1]],
            }),
        }
    }
    steps
}

#[test]
fn lines_give_the_steps_of_a_shaft_and_the_window_of_a_switch() {
    let round = |[x0, y0, x1, y1]: [f64; 4]| {
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
        corners.windows(2).map(|p| [p[0], p[1]]).collect::<Vec<Line>>()
    };
    // A body 10 mm wide with a shaft of 6 mm in front of it.
    let lines = [round([-5.0, 0.0, 5.0, 8.0]), round([-3.0, -15.0, 3.0, 0.0])].concat();
    let found = steps(&lines);
    let shaft = Step {
        x: [-3.0, 3.0],
        y: [-15.0, 0.0],
    };
    let body = Step {
        x: [-5.0, 5.0],
        y: [0.0, 8.0],
    };
    assert_eq!(found, [shaft, body]);
    // Two rectangles, one in the other, but not the line across the inner one.
    let mut lines = [round([-5.0, -2.0, 5.0, 2.0]), round([-2.0, -1.0, 2.0, 1.0])].concat();
    lines.push([[0.0, -1.0], [0.0, 1.0]]);
    let drawing = Drawing {
        loops: closed(&lines),
        ..Drawing::default()
    };
    assert_eq!(drawing.boxes().count(), 2);
    assert_eq!(drawing.window([10.0, 4.0]), Some([[-2.0, -1.0], [2.0, 1.0]]));
    // A line that goes on past a corner of a plate does not hide the plate.
    let mut lines = vec![[[0.0, 9.0], [0.0, 4.0]], [[0.0, 9.0], [-3.0, 9.0]]];
    lines.extend(round([0.0, 0.0, 6.0, 4.0]));
    assert_eq!(closed(&lines).len(), 1);
}
