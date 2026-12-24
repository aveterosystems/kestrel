//! Sets of equations whose answers are known.

use super::parallel::apply;
use super::*;
use crate::control::Control;

fn multiply(a: &Csr<f64>, x: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; a.rows()];
    apply(a, x, &mut y, |_, v| v);
    y
}

/// A square plate with one corner held at zero.
fn plate(n: usize) -> Csr<f64> {
    let at = |i: usize, j: usize| (j * n + i) as u32;
    let mut e = vec![(0, 0, 1.0)];
    let mut tie = |a: u32, b: u32, g: f64| e.extend([(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)]);
    for j in 0..n {
        for i in 0..n {
            if i + 1 < n {
                tie(at(i, j), at(i + 1, j), 1.0);
            }
            if j + 1 < n {
                tie(at(i, j), at(i, j + 1), 1.0);
            }
        }
    }
    Csr::from_entries(n * n, &e)
}

#[test]
fn large_sets_solve_in_few_steps() {
    let mut steps = vec![];
    for n in [60, 240] {
        let a = plate(n);
        let grid = Multigrid::new(&a, &Control::default()).unwrap();
        let exact: Vec<f64> = (0..n * n).map(|i| ((i * 7919) % 1000) as f64).collect();
        let b = multiply(&a, &exact);
        let mut x = vec![0.0; n * n];
        let done = solve(&a, &grid, &b, &mut x, 1e-10, 0.0, &Control::default()).unwrap();
        let worst = x.iter().zip(&exact).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-4, "{worst}");
        steps.push(done.steps);
    }
    // Sixteen times the size may not take much longer to settle.
    assert!(steps[1] < 40 && steps[1] < steps[0] + 12, "{steps:?}");
}

#[test]
fn values_tied_to_nothing_are_harmless() {
    let n = 1000;
    let mut e: Vec<_> = (0..n).map(|i| (i, i, 2.0)).collect();
    e.push((3, 4, -1.0));
    e.push((4, 3, -1.0));
    let a = Csr::from_entries(n as usize, &e);
    let grid = Multigrid::new(&a, &Control::default()).unwrap();
    let mut x = vec![0.0; n as usize];
    solve(
        &a,
        &grid,
        &vec![1.0; n as usize],
        &mut x,
        1e-10,
        0.0,
        &Control::default(),
    )
    .unwrap();
    assert!((x[0] - 0.5).abs() < 1e-9 && (x[3] - 1.0).abs() < 1e-9);
}
