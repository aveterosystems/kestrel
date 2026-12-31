//! How far planes may be from a rectangle before its cavity's resonances move. Each shape is solved by finite
//! differences, the wave equation's Neumann problem on squares, and held against the rectangle on the same squares.

/// What a shape takes out of the board, at a point in mm.
type Cut<'a> = dyn Fn(f64, f64) -> bool + 'a;

/// The lowest resonances, as the square roots of the two smallest eigenvalues that aren't zero, in 1/m.
fn lowest(inside: &[bool], [columns, rows]: [usize; 2], h: f64) -> [f64; 2] {
    let at = |c: usize, r: usize| r * columns + c;
    let mut neighbours = vec![vec![]; inside.len()];
    for r in 0..rows {
        for c in 0..columns {
            if !inside[at(c, r)] {
                continue;
            }
            if c + 1 < columns && inside[at(c + 1, r)] {
                neighbours[at(c, r)].push(at(c + 1, r));
                neighbours[at(c + 1, r)].push(at(c, r));
            }
            if r + 1 < rows && inside[at(c, r + 1)] {
                neighbours[at(c, r)].push(at(c, r + 1));
                neighbours[at(c, r + 1)].push(at(c, r));
            }
        }
    }
    let apply = |x: &[f64], out: &mut [f64]| {
        for i in 0..x.len() {
            out[i] = neighbours[i].iter().map(|&j| x[i] - x[j]).sum::<f64>() / (h * h);
        }
    };
    let mut found: Vec<Vec<f64>> = vec![];
    let mut values = [0.0; 2];
    for value in &mut values {
        let mut x: Vec<f64> = (0..inside.len())
            .map(|i| {
                if inside[i] {
                    ((i * 7919) % 101) as f64 - 50.0
                } else {
                    0.0
                }
            })
            .collect();
        for _ in 0..40 {
            clean(&mut x, inside, &found);
            x = solved(&apply, &x, inside, &found);
            clean(&mut x, inside, &found);
            let norm = x.iter().map(|v| v * v).sum::<f64>().sqrt();
            x.iter_mut().for_each(|v| *v /= norm);
        }
        let mut kx = vec![0.0; x.len()];
        apply(&x, &mut kx);
        *value = x.iter().zip(&kx).map(|(a, b)| a * b).sum::<f64>().sqrt();
        found.push(x);
    }
    values
}

/// Takes out the constant and the modes found already, which the Neumann problem would otherwise keep.
fn clean(x: &mut [f64], inside: &[bool], found: &[Vec<f64>]) {
    let count = inside.iter().filter(|i| **i).count() as f64;
    let mean = x.iter().sum::<f64>() / count;
    for (v, i) in x.iter_mut().zip(inside) {
        *v = if *i { *v - mean } else { 0.0 };
    }
    for mode in found {
        let along = x.iter().zip(mode).map(|(a, b)| a * b).sum::<f64>();
        x.iter_mut().zip(mode).for_each(|(v, m)| *v -= along * m);
    }
}

/// Conjugate gradients for K y = b, kept clear of the constant and the modes found.
fn solved(apply: &impl Fn(&[f64], &mut [f64]), b: &[f64], inside: &[bool], found: &[Vec<f64>]) -> Vec<f64> {
    let n = b.len();
    let (mut y, mut r, mut p, mut kp) = (vec![0.0; n], b.to_vec(), b.to_vec(), vec![0.0; n]);
    let mut rr: f64 = r.iter().map(|v| v * v).sum();
    let start = rr;
    for _ in 0..20_000 {
        if rr <= start * 1e-24 {
            break;
        }
        apply(&p, &mut kp);
        let alpha = rr / p.iter().zip(&kp).map(|(a, b)| a * b).sum::<f64>();
        for i in 0..n {
            y[i] += alpha * p[i];
            r[i] -= alpha * kp[i];
        }
        clean(&mut r, inside, found);
        let next: f64 = r.iter().map(|v| v * v).sum();
        for i in 0..n {
            p[i] = r[i] + next / rr * p[i];
        }
        rr = next;
    }
    y
}

/// The Xu board, 150 × 100 mm, on squares of `h` metres, with what `cut` takes out at a point in mm.
fn board(h: f64, cut: &Cut) -> (Vec<bool>, [usize; 2]) {
    let size = [(0.15 / h).round() as usize, (0.10 / h).round() as usize];
    let mut inside = vec![true; size[0] * size[1]];
    for r in 0..size[1] {
        for c in 0..size[0] {
            let (x, y) = ((c as f64 + 0.5) * h * 1e3, (r as f64 + 0.5) * h * 1e3);
            inside[r * size[0] + c] = !cut(x, y);
        }
    }
    (inside, size)
}

/// How far each of the two lowest resonances moves against the rectangle, as a share.
fn moved(h: f64, cut: &Cut) -> [f64; 2] {
    let (whole, size) = board(h, &|_, _| false);
    let (cut, _) = board(h, cut);
    let [one, two] = [lowest(&whole, size, h), lowest(&cut, size, h)];
    [two[0] / one[0] - 1.0, two[1] / one[1] - 1.0]
}

#[test]
#[ignore = "slow"]
fn the_squares_find_the_rectangles_own_resonances() {
    for h in [1e-3, 0.5e-3] {
        let (whole, size) = board(h, &|_, _| false);
        let [k10, k01] = lowest(&whole, size, h);
        let [e10, e01] = [std::f64::consts::PI / 0.15, std::f64::consts::PI / 0.10];
        println!(
            "h {h}: (1,0) {:+.4} %, (0,1) {:+.4} %",
            (k10 / e10 - 1.0) * 100.0,
            (k01 / e01 - 1.0) * 100.0
        );
        assert!((k10 / e10 - 1.0).abs() < 1e-3 && (k01 / e01 - 1.0).abs() < 1e-3);
    }
}

#[test]
#[ignore = "slow"]
fn what_the_planes_rule_lets_through_moves_the_resonances_less_than_one_per_cent() {
    // Each is as much as the rule of `planes` allows: 0.5 % of the area missing, 2 % more outer edge, holes of 1 mm.
    let notch = |x: f64, y: f64| x < 15.0 && y < 5.0;
    let slot = |x: f64, y: f64| (74.0..76.0).contains(&x) && y < 5.0;
    let antipads = |x: f64, y: f64| x % 10.0 < 1.0 && y % 20.0 < 1.0;
    let all = |x: f64, y: f64| (x < 15.0 && y < 2.5) || slot(x, y) || (x % 10.0 < 1.0 && y % 40.0 < 1.0);
    let cases: [(&str, &Cut<'_>); 4] = [
        ("notch", &notch),
        ("slot", &slot),
        ("antipads", &antipads),
        ("all", &all),
    ];
    for (name, cut) in cases {
        let [coarse, fine] = [1e-3, 0.5e-3].map(|h| moved(h, cut));
        println!(
            "{name}: (1,0) {:+.3} % and {:+.3} % on half the squares, (0,1) {:+.3} % and {:+.3} %",
            coarse[0] * 100.0,
            fine[0] * 100.0,
            coarse[1] * 100.0,
            fine[1] * 100.0
        );
        assert!(
            coarse.iter().chain(&fine).all(|m| m.abs() < 0.01),
            "{name}: {coarse:?} {fine:?}"
        );
    }
}
