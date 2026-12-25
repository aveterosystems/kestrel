//! Writes what an edge does between the planes at the layer changes that lose the most, as pictures in a row.
//! Run with `cargo run --release -p ecad-sim --example moving board.kicad_pcb NET picoseconds out.ppm`.

use std::io::Write;
use std::time::Instant;

use ecad_sim::signals::{Edge, Moving, Review};

const MOMENTS: usize = 8;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [file, net, picoseconds, out] = words.as_slice() else {
        return eprintln!("board, net, picoseconds and the file to write");
    };
    let board = ecad_kicad::load_board(file.as_ref()).expect("a board").board;
    let edge = Edge {
        rise: picoseconds.parse::<f64>().expect("a number") * 1e-12,
    };
    let review = Review::new(&board).expect("a whole stackup");
    let net = board.net(net).expect("a net of the board");
    let mut changes = review.layer_changes(net, edge);
    changes.retain(|c| c.lost.is_ok());
    changes.sort_by(|a, b| b.lost.unwrap().most.total_cmp(&a.lost.unwrap().most));
    let mut all: Vec<Moving> = vec![];
    for change in changes.iter().take(2) {
        let start = Instant::now();
        let found = review.moving(change, edge).expect("a field");
        println!(
            "{:?}: {} spaces in {:.2} s",
            change.lost,
            found.len(),
            start.elapsed().as_secs_f64()
        );
        all.extend(found);
    }
    write(&all, out).expect("a file that can be written");
}

fn write(all: &[Moving], out: &str) -> std::io::Result<()> {
    let cells = all.first().map_or(0, |m| m.cells);
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    writeln!(file, "P6 {} {} 255", cells * MOMENTS, cells * all.len())?;
    for moving in all {
        let (most, [from, to]) = (moving.peak().0, moving.span());
        println!(
            "{:?}: up to {:.3} V, {:.1} mm wide, {:.0} to {:.0} ps",
            moving.layers,
            most,
            moving.side / 1e6,
            from * 1e12,
            to * 1e12
        );
        let at = |i: usize| moving.weights(from + (to - from) * (i as f64 + 1.0) / MOMENTS as f64);
        let weights: Vec<_> = (0..MOMENTS).map(at).collect();
        for row in 0..cells {
            for weights in &weights {
                for column in 0..cells {
                    let v = moving.volts(row * cells + column, weights) / most;
                    let fade = |by: f32| (255.0 * (1.0 - by.clamp(0.0, 1.0))) as u8;
                    // Above nought it is red, and below blue.
                    file.write_all(&[fade(-v), fade(v.abs()), fade(v)])?;
                }
            }
        }
    }
    Ok(())
}
