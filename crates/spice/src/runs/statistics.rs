//! What many runs found, put together: the mean and standard deviation of one measurement, its
//! histogram, and the lowest and highest value of a signal at each point of the first run.
//!
//! The standard deviation is the sample one, with n − 1 (GUM, JCGM 100:2008, 4.2.2). Its mean is
//! known to within s/√n (4.2.3), which is how fast Monte Carlo closes in on the answer (JCGM
//! 101:2008, 7.2).

/// The mean and spread of the values of a measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    pub mean: f64,
    /// The sample standard deviation.
    pub deviation: f64,
    pub lowest: f64,
    pub highest: f64,
    pub count: usize,
}

/// How many of the values fall in each of equal bins from `low` to `high`.
#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    pub low: f64,
    pub high: f64,
    pub counts: Vec<usize>,
}

/// The spread of the values that are numbers, or `None` with fewer than two of them.
pub fn spread(values: &[f64]) -> Option<Spread> {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let count = finite.len();
    if count < 2 {
        return None;
    }
    let mean = finite.iter().sum::<f64>() / count as f64;
    let squares: f64 = finite.iter().map(|v| (v - mean).powi(2)).sum();
    let [lowest, highest] = finite
        .iter()
        .fold([f64::MAX, f64::MIN], |[a, b], v| [a.min(*v), b.max(*v)]);
    Some(Spread {
        mean,
        deviation: (squares / (count - 1) as f64).sqrt(),
        lowest,
        highest,
        count,
    })
}

/// The values in about √n bins, at least 5 and at most 40, so that each holds enough to show the
/// shape. `None` with fewer than two numbers.
pub fn histogram(values: &[f64]) -> Option<Histogram> {
    let found = spread(values)?;
    let bins = ((found.count as f64).sqrt().ceil() as usize).clamp(5, 40);
    let (low, high) = match found.highest > found.lowest {
        true => (found.lowest, found.highest),
        false => (found.lowest - 0.5, found.lowest + 0.5),
    };
    let mut counts = vec![0; bins];
    for value in values.iter().filter(|v| v.is_finite()) {
        let at = ((value - low) / (high - low) * bins as f64) as usize;
        counts[at.min(bins - 1)] += 1;
    }
    Some(Histogram { low, high, counts })
}

/// The value at `x` of a signal sampled at `scale`, straight between the points on each side, and
/// the end value beyond the ends.
pub fn value_at(scale: &[f64], values: &[f64], x: f64) -> f64 {
    if scale.len() < 2 || values.len() < scale.len() {
        return values.first().copied().unwrap_or(f64::NAN);
    }
    let after = scale.partition_point(|s| *s < x).clamp(1, scale.len() - 1);
    let (x0, x1, y0, y1) = (scale[after - 1], scale[after], values[after - 1], values[after]);
    match x1 == x0 {
        true => y1,
        false => y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0),
    }
}

/// The lowest and highest of the runs at each point of `scale`. Each run is its own scale and
/// values, as the time steps of runs differ.
pub fn envelope(scale: &[f64], runs: &[(&[f64], &[f64])]) -> [Vec<f64>; 2] {
    let mut low = vec![f64::MAX; scale.len()];
    let mut high = vec![f64::MIN; scale.len()];
    for (x, values) in runs {
        for (at, point) in scale.iter().enumerate() {
            let value = value_at(x, values, *point);
            if value.is_finite() {
                (low[at], high[at]) = (low[at].min(value), high[at].max(value));
            }
        }
    }
    [low, high]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spread_is_that_of_a_sample() {
        let found = spread(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]).unwrap();
        assert_eq!(found.mean, 5.0);
        // Σ(x − 5)² = 32, over n − 1 = 7.
        assert!((found.deviation - (32.0f64 / 7.0).sqrt()).abs() < 1e-12);
        assert_eq!((found.lowest, found.highest, found.count), (2.0, 9.0, 8));
        assert_eq!(spread(&[1.0, f64::NAN]), None);
    }

    #[test]
    fn a_histogram_counts_every_value_once() {
        let values: Vec<f64> = (0..100).map(f64::from).collect();
        let found = histogram(&values).unwrap();
        assert_eq!(found.counts, vec![10; 10]);
        assert_eq!((found.low, found.high), (0.0, 99.0));
        let same = histogram(&[3.0, 3.0, 3.0]).unwrap();
        assert_eq!(same.counts.iter().sum::<usize>(), 3);
    }

    #[test]
    fn envelopes_follow_runs_of_other_steps() {
        let scale = [0.0, 1.0, 2.0];
        let (x1, y1) = ([0.0, 2.0], [0.0, 2.0]);
        let (x2, y2) = ([0.0, 0.5, 2.0], [1.0, 1.0, 1.0]);
        let [low, high] = envelope(&scale, &[(&x1, &y1), (&x2, &y2)]);
        assert_eq!(low, [0.0, 1.0, 1.0]);
        assert_eq!(high, [1.0, 1.0, 2.0]);
        assert_eq!(value_at(&x1, &y1, 5.0), 2.0);
    }
}
