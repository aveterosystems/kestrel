//! The way down: Nesterov's method with the step of ePlace, algorithm 2, which goes as far as the slope changed over
//! the last step.
// shortcut: steps are not taken back as in the paper, so it ripples where slopes differ twentyfold; do so if the
// weights in `Global::eased` no longer even them out.

use super::pull::Place;

pub(super) struct Descent {
    /// Where the slope is asked for, a little further on than the places themselves.
    pub ahead: Vec<Place>,
    at: Vec<Place>,
    /// Where it was asked for before, and what it was there.
    last: Option<(Vec<Place>, Vec<Place>)>,
    momentum: f64,
}

impl Descent {
    pub fn from(at: &[Place]) -> Self {
        Self {
            ahead: at.to_vec(),
            at: at.to_vec(),
            last: None,
            momentum: 1.0,
        }
    }

    /// Goes down by the slope where it is ahead, at first by `short` at most, and gives the new places. `within` keeps
    /// them on the board.
    pub fn step(&mut self, push: Vec<Place>, short: f64, within: impl Fn(Place) -> Place) -> Vec<Place> {
        let length = match &self.last {
            None => short / push.iter().flatten().fold(1e-9f64, |most, v| most.max(v.abs())),
            Some((last, last_push)) => distance(&self.ahead, last) / distance(&push, last_push).max(1e-12),
        };
        let moved = |from: &[Place], by: &[Place], times: f64| -> Vec<Place> {
            let one = |(from, by): (&Place, &Place)| within([0, 1].map(|axis| from[axis] + times * by[axis]));
            from.iter().zip(by).map(one).collect()
        };
        let next = moved(&self.ahead, &push, -length);
        let faster = (1.0 + (4.0 * self.momentum * self.momentum + 1.0).sqrt()) / 2.0;
        let carry = (self.momentum - 1.0) / faster;
        let way: Vec<Place> = next
            .iter()
            .zip(&self.at)
            .map(|(a, b)| [a[0] - b[0], a[1] - b[1]])
            .collect();
        let ahead = moved(&next, &way, carry);
        self.last = Some((std::mem::replace(&mut self.ahead, ahead), push));
        self.momentum = faster;
        self.at.clone_from(&next);
        next
    }
}

fn distance(a: &[Place], b: &[Place]) -> f64 {
    let square = |(a, b): (&Place, &Place)| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    a.iter().zip(b).map(square).sum::<f64>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_finds_the_bottom_of_a_bowl() {
        // Steeper along one axis than the other, with the bottom at 3, -2.
        let slope = |p: &Place| [5.0 * (p[0] - 3.0), p[1] + 2.0];
        let mut descent = Descent::from(&[[50.0, 40.0]]);
        let mut at = vec![[0.0; 2]];
        for _ in 0..200 {
            let push = descent.ahead.iter().map(slope).collect();
            at = descent.step(push, 1.0, |p| p);
        }
        assert!(distance(&at, &[[3.0, -2.0]]) < 0.01, "{at:?}");
    }
}
