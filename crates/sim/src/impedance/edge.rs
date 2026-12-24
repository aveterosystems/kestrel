//! What the edge of a signal meets along a line whose impedance changes.
//!
//! An edge cannot tell apart what it passes within half the time it takes to rise, because what the far end of such
//! a stretch sends back still falls into what the near end does (IPC-TM-650 2.5.5.7a, 4.1.2). To the edge the
//! stretch is one line with the inductance and the capacitance of all that is in it. The tests hold this against
//! the waves themselves, bouncing at every change.

use std::collections::HashMap;

use ecad_model::Point;

/// A part of a line with one impedance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub ends: [Point; 2],
    /// Seconds from one end to the other.
    pub delay: f64,
    pub ohms: f64,
}

/// The lowest and the highest impedance that an edge meets on the line, in ohms. It rises from 10 to 90 % in `edge`
/// seconds, and beyond the ends of the line it meets `matched` ohms.
pub fn met_by_edge(line: &[Stretch], matched: f64, edge: f64) -> Option<[f64; 2]> {
    let ways = Ways::new(line);
    let mut met: Option<[f64; 2]> = None;
    // What it meets is lowest and highest where the stretch it takes in begins or ends at a change.
    let mut seen = vec![usize::MAX; ways.0.len()];
    for start in 0..ways.0.len() {
        ways.walk(line, start, edge / 2., matched, &mut seen, |ohms| {
            let [low, high] = met.unwrap_or([ohms; 2]);
            met = Some([low.min(ohms), high.max(ohms)]);
        });
    }
    met
}

/// For each place where stretches meet, those stretches and the places at their other ends.
struct Ways(Vec<Vec<(usize, usize)>>);

impl Ways {
    fn new(line: &[Stretch]) -> Self {
        let mut places: HashMap<Point, usize> = HashMap::new();
        let mut ways: Vec<Vec<(usize, usize)>> = vec![];
        for (i, stretch) in line.iter().enumerate() {
            let [from, to] = stretch.ends.map(|end| {
                *places.entry(end).or_insert_with(|| {
                    ways.push(vec![]);
                    ways.len() - 1
                })
            });
            ways[from].push((i, to));
            ways[to].push((i, from));
        }
        Self(ways)
    }

    /// Goes from a place down every way for `window` seconds, and tells the impedance of each way as a whole.
    fn walk(
        &self,
        line: &[Stretch],
        start: usize,
        window: f64,
        matched: f64,
        seen: &mut [usize],
        mut tell: impl FnMut(f64),
    ) {
        seen[start] = start;
        // A place, the seconds left, and the inductance and capacitance on the way there.
        let mut next = vec![(start, window, 0., 0.)];
        while let Some((place, left, henries, farads)) = next.pop() {
            let mut ended = true;
            for &(i, to) in &self.0[place] {
                if seen[to] == start {
                    continue;
                }
                seen[to] = start;
                ended = false;
                let Stretch { delay, ohms, .. } = line[i];
                let time = delay.min(left);
                let (henries, farads) = (henries + time * ohms, farads + time / ohms);
                if delay < left {
                    next.push((to, left - time, henries, farads));
                } else {
                    tell((henries / farads).sqrt());
                }
            }
            if ended {
                tell(((henries + left * matched) / (farads + left / matched)).sqrt());
            }
        }
    }
}
