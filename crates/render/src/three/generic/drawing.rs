//! What a footprint draws of a part on the fabrication layer beside its outline: a shaft, a button, a window.

use ecad_model::{Footprint, Layer, LayerKind, ShapeKind, to_mm};

use super::{
    pads::{drawn, points},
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
    /// Rectangles, the largest first, as `[min, max]`.
    pub boxes: Vec<[[f64; 2]; 2]>,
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
        let (mut circles, mut boxes, mut lines): (Vec<_>, Vec<_>, Vec<Line>) = (vec![], vec![], vec![]);
        for shape in drawn(footprint, layers, LayerKind::Fab) {
            let corners: Vec<[f64; 2]> = points(footprint, shape).into_iter().map(place).collect();
            match (&shape.kind, &corners[..]) {
                (ShapeKind::Circle { radius, .. }, [a, b]) => {
                    circles.push(([0, 1].map(|i| (a[i] + b[i]) / 2.0), to_mm(*radius)));
                }
                (ShapeKind::Rect { .. }, [a, b]) => {
                    let (a, b) = (*a, *b);
                    boxes.push([[a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]]);
                    let round = [a, [b[0], a[1]], b, [a[0], b[1]], a];
                    lines.extend(round.windows(2).map(|p| [p[0], p[1]]));
                }
                (kind, corners) => {
                    lines.extend(corners.windows(2).map(|p| [p[0], p[1]]));
                    if let (ShapeKind::Polygon(_), [first, .., last]) = (kind, corners) {
                        lines.push([*last, *first]);
                    }
                }
            }
        }
        lines.truncate(MOST);
        boxes.extend(closed(&lines));
        let area = |[min, max]: &Line| (max[0] - min[0]) * (max[1] - min[1]);
        boxes.sort_by(|a, b| area(b).total_cmp(&area(a)));
        boxes.dedup();
        circles.sort_by(|a, b| b.1.total_cmp(&a.1));
        let steps = steps(&lines);
        Self { circles, boxes, steps }
    }

    /// The largest rectangle inside a body of `size`, such as a window or a slot.
    pub fn window(&self, size: [f64; 2]) -> Option<Line> {
        let inside = |b: &&Line| (0..2).all(|i| b[0][i] > -size[i] / 2.0 + NEAR && b[1][i] < size[i] / 2.0 - NEAR);
        self.boxes.iter().find(inside).copied()
    }
}

/// The rectangles that single lines draw together: lines that meet at their ends and all lie on the box around them.
fn closed(lines: &[Line]) -> Vec<Line> {
    let meets = |a: &Line, b: &Line| {
        let near = |p: [f64; 2], q: [f64; 2]| (0..2).all(|i| (p[i] - q[i]).abs() < NEAR);
        a.iter().any(|p| b.iter().any(|q| near(*p, *q)))
    };
    let mut left: Vec<Line> = lines.to_vec();
    let mut found = vec![];
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut next = 0;
        while next < group.len() {
            let line = group[next];
            let (near, far): (Vec<_>, Vec<_>) = left.into_iter().partition(|l| meets(l, &line));
            group.extend(near);
            left = far;
            next += 1;
        }
        let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
        for (point, i) in group.iter().flatten().flat_map(|p| [(p, 0), (p, 1)]) {
            (min[i], max[i]) = (min[i].min(point[i]), max[i].max(point[i]));
        }
        let on_edge = |l: &Line| {
            (0..2).any(|i| {
                let on = |edge: f64| l.iter().all(|p| (p[i] - edge).abs() < NEAR);
                on(min[i]) || on(max[i])
            })
        };
        if group.len() >= 4 && group.iter().all(on_edge) {
            found.push([min, max]);
        }
    }
    found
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
        boxes: closed(&lines),
        ..Drawing::default()
    };
    assert_eq!(drawing.boxes.len(), 2);
    assert_eq!(drawing.window([10.0, 4.0]), Some([[-2.0, -1.0], [2.0, 1.0]]));
}
