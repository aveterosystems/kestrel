//! Lists the largest nets of a board and the parts on them, to pick sources and loads for a check.

#[path = "../tests/common/throwaway_reader.rs"]
mod throwaway_reader;
use std::collections::HashMap;

fn main() {
    for path in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let b = throwaway_reader::read(path.as_ref());
        println!(
            "{path}: {} copper layers, {} stackup, {} tracks, {} vias, {} parts, {:?}",
            b.copper().count(),
            b.stackup.len(),
            b.tracks.len(),
            b.vias.len(),
            b.footprints.len(),
            t.elapsed()
        );
        let mut score: HashMap<u32, f64> = HashMap::new();
        for z in b.zones.iter() {
            for f in &z.fills {
                let area: f64 = f
                    .outline
                    .windows(2)
                    .map(|w| w[0].x as f64 * w[1].y as f64 - w[1].x as f64 * w[0].y as f64)
                    .sum();
                *score.entry(z.net.0).or_default() += area.abs() / 2e12;
            }
        }
        let mut all: Vec<_> = score.into_iter().collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (net, area) in all.into_iter().take(8) {
            let mut parts: Vec<(usize, &str)> = b
                .footprints
                .iter()
                .map(|f| (f.pads.iter().filter(|p| p.net.0 == net).count(), f.reference()))
                .filter(|p| p.0 > 0)
                .collect();
            parts.sort_by(|a, b| b.cmp(a));
            println!(
                "  {} {:.0} mm² {:?}",
                b.nets[net as usize].name,
                area,
                &parts[..parts.len().min(9)]
            );
        }
    }
}
