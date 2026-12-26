//! The shapes that make a track longer, as Altium offers them: an accordion of many bends, a trombone of one that
//! grows, and a sawtooth.
//!
//! Each bend is drawn on one side of a straight base, from a place on it and along it. Square corners are cut at
//! 45 degrees, as KiCad's mitred meanders are.

use ecad_model::Point;

/// The shape of the bends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Many bends side by side, each as high as the amplitude.
    #[default]
    Accordion,
    /// One bend, as high as it has to be.
    Trombone,
    /// Teeth with straight sides.
    Sawtooth,
}

/// Bends along a base. Lengths are nanometres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bends {
    pub style: Style,
    /// From the middle of one leg to the middle of the next.
    pub spacing: f64,
    pub amplitude: f64,
    pub count: usize,
    /// How far tracks go beside the middle line, as those of a pair do. Corners are cut so that the inner track
    /// still has a leg between each two of them.
    pub keep: f64,
}

impl Bends {
    /// How much of the base they take.
    pub fn span(&self) -> f64 {
        if self.count == 0 {
            return 0.0;
        }
        let count = self.count as f64;
        match self.style {
            Style::Accordion | Style::Trombone => 4.0 * self.cut() + (2.0 * count - 1.0) * self.spacing,
            Style::Sawtooth => count * self.spacing,
        }
    }

    /// The places they go through, from the start to the end of their span, before they are put on the board:
    /// along the base is `x`, and up from it is `y`.
    pub fn local(&self) -> Vec<(f64, f64)> {
        if self.count == 0 {
            return vec![(0.0, 0.0)];
        }
        let (s, a, c) = (self.spacing, self.amplitude, self.cut());
        let mut square = vec![(0.0, 0.0)];
        match self.style {
            Style::Accordion | Style::Trombone => {
                for n in 0..self.count {
                    // A straight piece before the first corner, so that the track goes on straight from the base.
                    let x = 2.0 * c + n as f64 * 2.0 * s;
                    square.extend([(x, 0.0), (x, a), (x + s, a), (x + s, 0.0)]);
                }
            }
            Style::Sawtooth => {
                for n in 0..self.count {
                    let x = n as f64 * s;
                    square.extend([(x + s / 2.0, a), (x + s, 0.0)]);
                }
            }
        }
        if self.style != Style::Sawtooth {
            square.push((self.span(), 0.0));
            return cut_corners(&square, c);
        }
        square
    }

    /// How much longer than the base they are.
    pub fn extra(&self) -> f64 {
        let points = self.local();
        let along: f64 = points
            .windows(2)
            .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
            .sum();
        along - self.span()
    }

    /// On the board: from `from`, going `along`, with `left` the side that they are on.
    pub fn placed(&self, from: Point, along: (f64, f64), left: (f64, f64)) -> Vec<Point> {
        let to_board = |(x, y): (f64, f64)| {
            Point::new(
                from.x + (along.0 * x + left.0 * y).round() as i64,
                from.y + (along.1 * x + left.1 * y).round() as i64,
            )
        };
        self.local().into_iter().map(to_board).collect()
    }

    /// How far square corners are cut back.
    fn cut(&self) -> f64 {
        let usual = self.spacing.min(self.amplitude) / 2.5;
        match self.style {
            Style::Sawtooth => 0.0,
            _ if self.keep > 0.0 => usual.max(0.6 * self.keep).min((self.spacing - self.keep) / 2.0),
            _ => usual,
        }
    }
}

/// Every corner between the first and the last place cut back by `by` on both of its legs.
fn cut_corners(points: &[(f64, f64)], by: f64) -> Vec<(f64, f64)> {
    let toward = |from: (f64, f64), to: (f64, f64)| {
        let length = (to.0 - from.0).hypot(to.1 - from.1).max(1e-9);
        (
            from.0 + (to.0 - from.0) * by / length,
            from.1 + (to.1 - from.1) * by / length,
        )
    };
    let mut out = vec![points[0]];
    for corner in points.windows(3) {
        let [before, at, after] = [corner[0], corner[1], corner[2]];
        let is_straight = ((at.0 - before.0) * (after.1 - at.1) - (at.1 - before.1) * (after.0 - at.0)).abs() < 1e-6;
        if is_straight || by <= 0.0 {
            out.push(at);
        } else {
            out.extend([toward(at, before), toward(at, after)]);
        }
    }
    out.extend(points.last());
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bends(style: Style, count: usize) -> Bends {
        Bends {
            style,
            spacing: 600_000.0,
            amplitude: 1_000_000.0,
            count,
            keep: 0.0,
        }
    }

    #[test]
    fn each_bend_of_an_accordion_adds_twice_its_height_less_its_cut_corners() {
        let cut = 600_000.0 / 2.5;
        // Each of the four corners of a bend loses two cuts and gains their diagonal.
        let per_bend = 2.0 * 1_000_000.0 - 4.0 * (2.0 - 2f64.sqrt()) * cut;
        for count in 1..4 {
            let extra = bends(Style::Accordion, count).extra();
            assert!((extra - count as f64 * per_bend).abs() < 1e-6, "{count}: {extra}");
        }
        assert_eq!(bends(Style::Accordion, 3).span(), 4.0 * cut + 5.0 * 600_000.0);
    }

    #[test]
    fn a_tooth_adds_its_two_sides_less_its_width() {
        let side = 300_000f64.hypot(1_000_000.0);
        let extra = bends(Style::Sawtooth, 2).extra();
        assert!((extra - 2.0 * (2.0 * side - 600_000.0)).abs() < 1e-6);
    }

    #[test]
    fn bends_start_and_end_on_the_base() {
        for style in [Style::Accordion, Style::Trombone, Style::Sawtooth] {
            let b = bends(style, 2);
            let points = b.local();
            assert_eq!(points[0], (0.0, 0.0));
            assert_eq!(*points.last().unwrap(), (b.span(), 0.0));
            assert!(points.iter().all(|p| p.1 >= 0.0 && p.1 <= 1_000_000.0));
        }
    }
}
