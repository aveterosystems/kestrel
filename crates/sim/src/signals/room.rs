//! Room for the openings of ground vias. Waves are followed from one round opening to the next, which
//! only holds while none reaches into another. How wide the opening of a ground via is hardly matters to
//! the signal, so it gives way.

use super::planes::{Barrel, End, Meets};

/// The signal vias as they are, and of the ground vias those that stand before the end of the planes,
/// with openings that keep clear of everything else.
pub fn with_room(signals: Vec<Barrel>, grounds: Vec<Barrel>, end: Option<End>) -> Vec<Barrel> {
    let before = |b: &Barrel| end.map_or(f64::INFINITY, |e| e.from(b.at) * e.from([0.0; 2]).signum());
    let standing: Vec<Barrel> = grounds.into_iter().filter(|g| before(g) > g.radius).collect();
    let room = |(i, ground): (usize, &Barrel)| {
        let from = |other: &Barrel| (other.at[0] - ground.at[0]).hypot(other.at[1] - ground.at[1]);
        let to_signals = signals.iter().map(|s| from(s) - s.opening);
        let others = standing.iter().enumerate().filter(|(j, _)| *j != i);
        let to_grounds = others.map(|(_, g)| from(g) / 2.0);
        to_signals.chain(to_grounds).fold(before(ground), f64::min)
    };
    let fitted = |(i, ground): (usize, &Barrel)| {
        let opening = ground.opening.min(CLEAR * room((i, ground)));
        let fits = opening > ground.radius || !ground.meets.contains(&Meets::Open);
        fits.then(|| Barrel {
            opening,
            ..ground.clone()
        })
    };
    let fitting: Vec<Barrel> = standing.iter().enumerate().filter_map(fitted).collect();
    signals.into_iter().chain(fitting).collect()
}

/// Of the room there is, so that no two edges touch.
const CLEAR: f64 = 0.95;

#[cfg(test)]
mod tests {
    use super::*;

    fn barrel(x: f64, opening: f64, meets: Meets) -> Barrel {
        Barrel {
            at: [x, 0.0],
            radius: 0.1,
            opening,
            meets: vec![Meets::Joined, meets],
        }
    }

    #[test]
    fn openings_keep_clear() {
        let signal = barrel(0.0, 0.5, Meets::Open);
        let end = Some(End {
            at: [4.0, 0.0],
            angle: std::f64::consts::FRAC_PI_2,
        });
        let grounds = vec![
            barrel(1.0, 2.0, Meets::Open),
            barrel(-3.0, 0.3, Meets::Open),
            barrel(3.7, 2.0, Meets::Open),
            barrel(5.0, 0.3, Meets::Open),
            barrel(0.55, 2.0, Meets::Open),
            barrel(-0.55, 2.0, Meets::Joined),
        ];
        let found = with_room(vec![signal.clone()], grounds, end);
        assert_eq!(found[0], signal);
        let openings: Vec<(f64, f64)> = found[1..].iter().map(|b| (b.at[0], b.opening)).collect();
        // One gives way to its neighbour, one had room, one gives way to the end. One is past the end and
        // one has no room. The last is joined, so it has no opening.
        assert_eq!(openings.len(), 4);
        assert!((openings[0].1 - 0.95 * 0.225).abs() < 1e-12);
        assert_eq!(openings[1], (-3.0, 0.3));
        assert!((openings[2].1 - 0.95 * 0.3).abs() < 1e-12);
        assert_eq!(openings[3].0, -0.55);
    }
}
