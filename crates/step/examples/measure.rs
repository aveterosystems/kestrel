//! Reads `number path` lines and prints for each: number, ok, box, area, volume, triangles, colours, ms, failed faces.
//! `measure folder tolerance < list`. The numbers can be set beside those of another program.

use std::{collections::BTreeMap, io::BufRead, path::Path, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = Path::new(args.first().map_or(".", |a| a));
    let tolerance: f64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0.01);
    std::panic::set_hook(Box::new(|_| {}));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Some((number, path)) = line.split_once(' ') else {
            continue;
        };
        let start = Instant::now();
        let mesh = std::panic::catch_unwind(|| {
            let data = std::fs::read(folder.join(path)).map_err(|e| e.to_string())?;
            Ok::<_, String>(ecad_step::Model::new(&data).map_err(|e| e.to_string())?.mesh(tolerance))
        });
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let mesh = match mesh {
            Ok(Ok(m)) => m,
            Ok(Err(why)) => {
                println!("{number} error {ms:.2} {why}");
                continue;
            }
            Err(_) => {
                println!("{number} panic {ms:.2}");
                continue;
            }
        };
        let (mut lo, mut hi, mut area, mut volume, mut count) = ([f64::MAX; 3], [f64::MIN; 3], 0.0, 0.0, 0);
        let mut colours: BTreeMap<String, f64> = BTreeMap::new();
        for piece in &mesh.pieces {
            let mut own = 0.0;
            for t in piece.indices.as_chunks::<3>().0 {
                let p = t.map(|i| glam::Vec3::from(piece.vertices[i as usize].at).as_dvec3());
                for q in p {
                    lo = [0, 1, 2].map(|k| lo[k].min(q[k]));
                    hi = [0, 1, 2].map(|k| hi[k].max(q[k]));
                }
                let n = (p[1] - p[0]).cross(p[2] - p[0]);
                own += n.length() / 2.0;
                volume += p[0].dot(n) / 6.0;
            }
            area += own;
            count += piece.indices.len() / 3;
            let c = piece.colour.map(|c| format!("{c:.3}")).join(",");
            *colours.entry(c).or_default() += own;
        }
        let colours: Vec<String> = colours.iter().map(|(c, a)| format!("{c}:{a:.4}")).collect();
        println!(
            "{number} ok {} {} {} {} {} {} {area} {volume} {count} {} {ms:.2} {} {}",
            lo[0],
            lo[1],
            lo[2],
            hi[0],
            hi[1],
            hi[2],
            colours.len(),
            colours.join(";"),
            mesh.failed
        );
    }
}
