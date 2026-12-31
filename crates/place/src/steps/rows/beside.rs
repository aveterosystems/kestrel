//! Parts beside each other in a row, each as close as can be to where it wants to be.

/// A part as it is to be turned, with its place at the origin.
#[derive(Clone, Copy)]
pub(super) struct Wide {
    /// Where its middle would be along the row by itself.
    pub wants: f64,
    /// Half its size along the row.
    pub half: f64,
}

/// Places along a row for parts in the order of their pins, with the least sum of squares of how far each is off. Those
/// that would overlap are taken together at the mean of what they want: M. Ayer et al., "An Empirical Distribution
/// Function for Sampling with Incomplete Information", Annals of Mathematical Statistics 26(4), 1955.
pub(super) fn beside_each_other(row: &[Wide]) -> Vec<f64> {
    // How far each is from the first when all touch.
    let mut from_first = Vec::with_capacity(row.len());
    let mut at = 0.0;
    for (n, one) in row.iter().enumerate() {
        at += if n > 0 { row[n - 1].half + one.half + 1.0 } else { 0.0 };
        from_first.push(at);
    }
    let mut groups: Vec<(f64, usize)> = Vec::new();
    for (one, from) in row.iter().zip(&from_first) {
        let mut group = (one.wants - from, 1);
        while let Some(&(mean, count)) = groups.last()
            && mean > group.0
        {
            groups.pop();
            let all = count + group.1;
            group = ((mean * count as f64 + group.0 * group.1 as f64) / all as f64, all);
        }
        groups.push(group);
    }
    let starts = groups
        .iter()
        .flat_map(|&(mean, count)| std::iter::repeat_n(mean, count));
    starts.zip(from_first).map(|(start, from)| start + from).collect()
}

/// Which of two ways round each part stands, so that all are as close as can be to where they want to be. It
/// starts from all the same way round and from neighbours that face each other in twos, and turns each while that helps.
pub(super) fn ways_round(row: &[[Wide; 2]]) -> Vec<usize> {
    let cost = |ways: &[usize]| {
        let chosen: Vec<Wide> = row.iter().zip(ways).map(|(part, way)| part[*way]).collect();
        let places = beside_each_other(&chosen);
        let off = chosen.iter().zip(&places).map(|(one, at)| (one.wants - at).powi(2));
        off.sum::<f64>()
    };
    let settled = |mut ways: Vec<usize>| {
        let mut least = cost(&ways);
        let mut unchanged = 0;
        while unchanged < row.len() {
            for n in 0..row.len() {
                ways[n] = 1 - ways[n];
                let now = cost(&ways);
                // A square micrometre less isn't worth turning for.
                if now < least - 1e6 {
                    (least, unchanged) = (now, 0);
                } else {
                    ways[n] = 1 - ways[n];
                    unchanged += 1;
                }
            }
        }
        (least, ways)
    };
    let in_twos = |first: usize| (0..row.len()).map(|n| (n + first) % 2).collect();
    let all = [vec![0; row.len()], in_twos(0), in_twos(1)].map(settled);
    let best = all.into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
    best.map(|(_, ways)| ways).unwrap_or_default()
}
