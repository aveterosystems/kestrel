//! Where a text can go. Round a part: along each of its four sides, from corner to corner, at a few distances. That
//! has in it the eight places round a point of Christensen, Marks and Shieber. Inside the part comes later, as the
//! name can't be read there once the part is fitted. At a pad: straight out from it. Over the board: anywhere, a corner
//! before the middle.

use ecad_model::{Nm, Point, Rect};

/// How far a name is from its part, the nearest first.
const GAPS: [Nm; 4] = [150_000, 400_000, 800_000, 1_500_000];
/// How much further a caption can be, as other captions can stand between it and its part.
const FAR_GAPS: [Nm; 3] = [2_500_000, 4_000_000, 5_500_000];
/// How many places there are at least from the middle of a side to its end, and at most.
const STEPS: std::ops::RangeInclusive<Nm> = 4..=12;
/// How far a mark can be from its pad, beyond the edge of the part.
const MARK_REACH: f64 = 3e6;
/// How many places there are over a board from one side to the other, and how near to each other they are at least.
const OVER: Nm = 40;
const OVER_STEP: Nm = 500_000;
/// Texts are put at multiples of this.
const GRID: Nm = 10_000;

/// A place for the middle of a name, and what it costs that it isn't the best one, from 0 to about 0.3.
pub(super) struct Choice {
    pub middle: Point,
    pub cost: f64,
}

/// Places beside a part for a text whose box is of this size. `is_turned` says that it is read from the right, and
/// `goes_far` that other texts can stand between it and the part.
pub(super) fn beside(around: &Rect, size: Point, is_turned: bool, goes_far: bool) -> Vec<Choice> {
    let far = if goes_far { &FAR_GAPS[..] } else { &[] };
    let mut choices = Vec::new();
    let middle = middle(around);
    let half = Point::new(
        (around.max.x - around.min.x + size.x) / 2,
        (around.max.y - around.min.y + size.y) / 2,
    );
    let is_tall = half.y - size.y / 2 > half.x - size.x / 2;
    for (rank, side) in [(0, -1), (0, 1), (1, 0), (-1, 0)].into_iter().enumerate() {
        let is_above_or_below = side.0 == 0;
        // Above is best, and a name along the longer side of its part is as good.
        let turned = match (is_turned, is_above_or_below) {
            (false, _) => 0.0,
            (true, false) if is_tall => 0.0,
            (true, false) => 0.1,
            (true, true) => 0.15,
        };
        let along = if is_above_or_below { half.x } else { half.y };
        let letters = if is_above_or_below { size.x } else { size.y };
        let steps = (2 * along / letters.max(1)).clamp(*STEPS.start(), *STEPS.end());
        for (ring, gap) in GAPS.iter().chain(far).enumerate() {
            for step in -steps..=steps {
                let slid = along * step / steps;
                let by = match is_above_or_below {
                    true => Point::new(slid, side.1 * (half.y + gap)),
                    false => Point::new(side.0 * (half.x + gap), slid),
                };
                let off_middle = step.abs() as f64 / steps as f64;
                choices.push(Choice {
                    middle: middle + by,
                    cost: 0.02 * rank as f64 + turned + 0.06 * off_middle + 0.08 * ring as f64,
                });
            }
        }
    }
    choices
}

/// Places inside a part.
pub(super) fn inside(around: &Rect, size: Point) -> Vec<Choice> {
    let room = around.max - around.min - size;
    if room.x < 0 || room.y < 0 {
        return Vec::new();
    }
    let middle = middle(around);
    let thirds = [0, -1, 1];
    let choice = |(x, y): (Nm, Nm)| Choice {
        middle: middle + Point::new(room.x * x / 4, room.y * y / 4),
        cost: 0.02 * (x.abs() + y.abs()) as f64,
    };
    thirds
        .into_iter()
        .flat_map(|y| thirds.map(|x| (x, y)))
        .map(choice)
        .collect()
}

/// Places straight out from a pad, beyond the part round it.
pub(super) fn at_pad(around: &Rect, pad: Point, size: Point) -> Vec<Choice> {
    let mut choices = Vec::new();
    for (ring, gap) in GAPS.into_iter().enumerate() {
        let (x, y) = (gap + size.x / 2, gap + size.y / 2);
        let out = [
            Point::new(around.min.x - x, pad.y),
            Point::new(around.max.x + x, pad.y),
            Point::new(pad.x, around.min.y - y),
            Point::new(pad.x, around.max.y + y),
        ];
        choices.extend(out.into_iter().filter_map(|middle| {
            let beyond = middle.distance(pad) - size.x.max(size.y) as f64 / 2.0;
            let cost = 0.08 * ring as f64 + 0.05 * beyond / 1e6;
            (beyond <= MARK_REACH).then_some(Choice { middle, cost })
        }));
    }
    choices
}

/// Places anywhere on a board, those near a corner first, where a title is looked for.
pub(super) fn over(board: &Rect, size: Point) -> Vec<Choice> {
    let room = board.max - board.min - size;
    if room.x < 0 || room.y < 0 {
        return Vec::new();
    }
    let step = (room.x.max(room.y) / OVER).max(OVER_STEP);
    let first = board.min + Point::new(size.x / 2, size.y / 2);
    let from_side = |at: Nm, room: Nm| at.min(room - at) as f64 / room.max(1) as f64;
    let at = |(x, y): (Nm, Nm)| Choice {
        middle: first + Point::new(x, y),
        cost: 0.2 * (from_side(x, room.x) + from_side(y, room.y)),
    };
    let levels = (0..=room.y / step).map(|n| n * step);
    let along = |y: Nm| (0..=room.x / step).map(move |n| (n * step, y));
    levels.flat_map(along).map(at).collect()
}

/// How far a text at `at` goes to have the middle of its letters at a place, on the grid.
pub(super) fn way(at: Point, letters: &Rect, to: Point) -> Point {
    let on_grid = |v: Nm| (v + GRID / 2).div_euclid(GRID) * GRID;
    let there = at + to - middle(letters);
    Point::new(on_grid(there.x), on_grid(there.y)) - at
}

fn middle(r: &Rect) -> Point {
    Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
}
