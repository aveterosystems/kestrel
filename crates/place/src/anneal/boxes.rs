//! Boxes laid out for finding quickly which of them are at a place: most of the time of annealing goes into that.

use ecad_model::{Nm, Rect};

/// Whole micrometres are close enough to leave most out, and let the processor compare many at once.
const COARSE: Nm = 1000;
const AT_ONCE: usize = 16;

/// A list of boxes, a little larger than they are.
#[derive(Default)]
pub(super) struct Boxes {
    blocks: Vec<Block>,
}

/// The left sides of some boxes, then their tops, right sides and bottoms.
#[derive(Clone, Copy)]
struct Block([[i32; AT_ONCE]; 4]);

impl Boxes {
    pub fn new(boxes: impl ExactSizeIterator<Item = Rect>) -> Self {
        let nothing = coarse(&Rect::EMPTY).map(|side| [side; AT_ONCE]);
        let mut all = Self {
            blocks: vec![Block(nothing); boxes.len().div_ceil(AT_ONCE)],
        };
        boxes.enumerate().for_each(|(n, r)| all.set(n, &r));
        all
    }

    pub fn set(&mut self, n: usize, r: &Rect) {
        let Block(sides) = &mut self.blocks[n / AT_ONCE];
        sides
            .iter_mut()
            .zip(coarse(r))
            .for_each(|(sides, side)| sides[n % AT_ONCE] = side);
    }

    /// Calls `found` with each that may touch `r`, in order. None of the others does.
    pub fn at(&self, r: &Rect, mut found: impl FnMut(usize)) {
        let [left, top, right, bottom] = coarse(r);
        for (n, Block([lefts, tops, rights, bottoms])) in self.blocks.iter().enumerate() {
            // Without a branch in it, this is worked out for several boxes at once.
            let mut hits = [0u32; AT_ONCE];
            for at in 0..AT_ONCE {
                let is_level = (lefts[at] <= right) & (rights[at] >= left);
                hits[at] = u32::from(is_level & (tops[at] <= bottom) & (bottoms[at] >= top));
            }
            if hits.iter().sum::<u32>() > 0 {
                (0..AT_ONCE)
                    .filter(|&at| hits[at] > 0)
                    .for_each(|at| found(n * AT_ONCE + at));
            }
        }
    }
}

/// Left, top, right and bottom. A box that holds nothing touches no other.
fn coarse(r: &Rect) -> [i32; 4] {
    let whole = |v: Nm| v.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
    let (low, high) = (
        |v: Nm| whole(v.div_euclid(COARSE)),
        |v: Nm| whole(v.div_euclid(COARSE).saturating_add(1)),
    );
    [low(r.min.x), low(r.min.y), high(r.max.x), high(r.max.y)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::Point;

    #[test]
    fn finds_all_that_touch_and_none_far_off() {
        let square = |x: Nm, y: Nm| Rect::around([Point::new(x, y), Point::new(x + 10_000, y + 10_000)]);
        let mut boxes = Boxes::new((0..40i32).map(|n| square(Nm::from(n) * 20_000, 0)));
        let at = |boxes: &Boxes, r: &Rect| {
            let mut found = Vec::new();
            boxes.at(r, |n| found.push(n));
            found
        };
        assert_eq!(at(&boxes, &square(15_000, 5_000)), [1]);
        assert_eq!(at(&boxes, &square(390_000, 10_000)), [19, 20]);
        assert_eq!(
            at(&boxes, &Rect::around([Point::ZERO, Point::new(1_000_000, 0)])).len(),
            40
        );
        boxes.set(1, &Rect::EMPTY);
        assert!(at(&boxes, &square(15_000, 5_000)).is_empty() && at(&boxes, &Rect::EMPTY).is_empty());
    }
}
