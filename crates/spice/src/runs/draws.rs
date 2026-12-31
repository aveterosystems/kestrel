//! The values parts take in Monte Carlo runs, and at the corners of worst case.
//!
//! Monte Carlo propagates the parts' spreads to the result by drawing each part at random and
//! running the circuit, as JCGM 101:2008 (Supplement 1 to the GUM) describes. A tolerance of ±a
//! with nothing more known is a rectangular spread, standard deviation a/√3 (GUM, JCGM 100:2008,
//! 4.3.7). Gaussian takes ±a as three standard deviations, an interval that holds 99.73 % of
//! parts (GUM 4.3.4 recovers a standard deviation from an interval in the same way). The draws
//! come from SplitMix64 (Steele, Lea and Flood, "Fast splittable pseudorandom number generators",
//! OOPSLA 2014), Gaussian ones by the Box–Muller transform (Box and Muller, Ann. Math. Statist.
//! 29, 1958), so that a seed gives the same runs on every computer.

use super::Tunable;

/// How a part's value is spread inside its tolerance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Distribution {
    /// Every value inside the tolerance alike.
    #[default]
    Uniform,
    /// Normal, the tolerance being three standard deviations.
    Gaussian,
}

/// A part with its tolerance, how far either way it may be, in its own unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Varied {
    pub part: Tunable,
    pub tolerance: f64,
}

impl Varied {
    /// Every part of the netlist that has a tolerance and can be changed between runs.
    pub fn all(netlist: &crate::Netlist) -> Vec<Self> {
        let with = netlist.elements.iter().filter(|e| !e.tolerance.is_empty());
        let varied = with.filter_map(|element| {
            let part = Tunable::find(netlist, &element.reference).ok()?;
            let tolerance = super::tolerance(&element.tolerance, part.value)?;
            Some(Self { part, tolerance })
        });
        varied.collect()
    }
}

/// The most parts worst case takes, as it runs every corner: 2¹⁰ runs.
pub const MOST_CORNERS: usize = 10;

/// For each of `runs` runs, the value of each part drawn from its spread. A Gaussian draw beyond
/// the tolerance is kept, as real parts outside it are rare but there.
pub fn draws(parts: &[Varied], runs: usize, distribution: Distribution, seed: u64) -> Vec<Vec<f64>> {
    let mut random = SplitMix(seed);
    let mut one = |part: &Varied| {
        let off = match distribution {
            Distribution::Uniform => (2.0 * random.unit() - 1.0) * part.tolerance,
            Distribution::Gaussian => random.normal() * part.tolerance / 3.0,
        };
        part.part.value + off
    };
    (0..runs).map(|_| parts.iter().map(&mut one).collect()).collect()
}

/// Every part at each end of its tolerance, in every combination, or why there are too many.
pub fn corners(parts: &[Varied]) -> Result<Vec<Vec<f64>>, String> {
    if parts.is_empty() {
        return Err("No part has a tolerance. Give parts a Tolerance field, such as ±1%.".into());
    }
    if parts.len() > MOST_CORNERS {
        return Err(format!(
            "Worst case tries every corner, so it takes at most {MOST_CORNERS} parts with tolerances. This has {}.",
            parts.len()
        ));
    }
    let corner = |bits: usize| {
        let ends = parts.iter().enumerate();
        ends.map(|(at, p)| p.part.value + if bits >> at & 1 == 1 { p.tolerance } else { -p.tolerance })
            .collect()
    };
    Ok((0..1usize << parts.len()).map(corner).collect())
}

struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform on [0, 1), from the top 53 bits.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        // 1 − u is above 0, so its logarithm is finite.
        let (u, v) = (1.0 - self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::spread;

    fn resistor(value: f64, tolerance: f64) -> Varied {
        Varied {
            part: Tunable::for_test("R1", value),
            tolerance,
        }
    }

    #[test]
    fn splitmix_gives_its_published_sequence() {
        // The first outputs for seed 1234567, from the reference C of Vigna's splitmix64.c.
        let mut random = SplitMix(1_234_567);
        assert_eq!(random.next(), 6_457_827_717_110_365_317);
        assert_eq!(random.next(), 3_203_168_211_198_807_973);
    }

    #[test]
    fn draws_have_the_spread_their_distribution_gives() {
        let parts = [resistor(1000.0, 10.0)];
        let uniform: Vec<f64> = draws(&parts, 40_000, Distribution::Uniform, 7)
            .into_iter()
            .map(|d| d[0])
            .collect();
        assert!(uniform.iter().all(|v| (990.0..=1010.0).contains(v)));
        let found = spread(&uniform).unwrap();
        // a/√3 = 5.7735; the error of a sample deviation of 40 000 is about 0.3 %.
        assert!(
            (found.deviation / (10.0 / 3f64.sqrt()) - 1.0).abs() < 0.015,
            "{found:?}"
        );
        assert!((found.mean - 1000.0).abs() < 0.1, "{found:?}");
        let gaussian: Vec<f64> = draws(&parts, 40_000, Distribution::Gaussian, 7)
            .into_iter()
            .map(|d| d[0])
            .collect();
        let found = spread(&gaussian).unwrap();
        assert!((found.deviation / (10.0 / 3.0) - 1.0).abs() < 0.015, "{found:?}");
        assert_eq!(
            draws(&parts, 3, Distribution::Gaussian, 7),
            draws(&parts, 3, Distribution::Gaussian, 7)
        );
    }

    #[test]
    fn corners_are_every_end_of_every_part() {
        let parts = [resistor(1000.0, 10.0), resistor(3000.0, 30.0)];
        let found = corners(&parts).unwrap();
        assert_eq!(
            found,
            [[990.0, 2970.0], [1010.0, 2970.0], [990.0, 3030.0], [1010.0, 3030.0]]
        );
        assert!(corners(&[]).is_err());
        let many = vec![resistor(1.0, 0.1); MOST_CORNERS + 1];
        assert!(corners(&many).unwrap_err().contains("at most 10"));
    }
}
