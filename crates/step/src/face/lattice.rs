//! Points between the edges of a curved face, so that its middle bends too.

use glam::DVec2;

use super::filling::Whole;

/// Places inside a shape one step apart, and none too close to its edge.
pub(super) fn lattice(shape: &[Vec<Whole>], fine: f64) -> Vec<Whole> {
    let sides: Vec<[DVec2; 2]> = shape
        .iter()
        .flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)))
        .map(|(a, b)| [a, b].map(|p| DVec2::new(p.x as f64, p.y as f64) / fine))
        .collect();
    let top = sides.iter().fold(0.0, |m: f64, s| m.max(s[0].y));
    let mut out = vec![];
    for j in 0..=top.floor() as i32 {
        // Off the whole numbers, which is where edges tend to lie.
        let y = j as f64 + 0.5;
        let near: Vec<_> = sides
            .iter()
            .filter(|s| s[0].y.min(s[1].y) < y + 0.35 && s[0].y.max(s[1].y) > y - 0.35)
            .collect();
        let mut cross: Vec<f64> = near
            .iter()
            .filter(|s| (s[0].y > y) != (s[1].y > y))
            .map(|s| s[0].x + (s[1].x - s[0].x) * (y - s[0].y) / (s[1].y - s[0].y))
            .collect();
        cross.sort_by(f64::total_cmp);
        for pair in cross.as_chunks::<2>().0 {
            for i in (pair[0] - 0.5).ceil() as i32..=(pair[1] - 0.5).floor() as i32 {
                let p = DVec2::new(i as f64 + 0.5, y);
                let clear = near.iter().all(|s| {
                    let (d, q) = (s[1] - s[0], p - s[0]);
                    (q - d * (q.dot(d) / d.length_squared().max(1e-30)).clamp(0.0, 1.0)).length_squared() > 0.12
                });
                if clear {
                    out.push(Whole::new((p.x * fine) as i32, (p.y * fine) as i32));
                }
            }
        }
    }
    out
}
