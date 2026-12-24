//! Merging values into groups, for the next smaller matrix of a multigrid.

use super::Csr;

/// Groups each value with those it is strongly tied to. `u32::MAX` marks one with no strong ties.
pub(super) fn groups(a: &Csr<f64>, strong: impl Fn(usize, u32, f64) -> bool) -> (Vec<u32>, usize) {
    const NONE: u32 = u32::MAX;
    let n = a.rows();
    let mut group = vec![NONE; n];
    let mut count = 0u32;
    let ties = |i: usize| a.row(i).filter(move |e| e.0 as usize != i);
    // Whole groups first, each a value and everything around it.
    for i in 0..n {
        if group[i] != NONE {
            continue;
        }
        let (mut any, mut clear) = (false, true);
        for (j, v) in ties(i) {
            if strong(i, j, v) {
                any = true;
                clear &= group[j as usize] == NONE;
            }
        }
        if any && clear {
            group[i] = count;
            for (j, v) in ties(i) {
                if strong(i, j, v) {
                    group[j as usize] = count;
                }
            }
            count += 1;
        }
    }
    // What is left joins the group it is tied to most.
    let first = group.clone();
    for (i, group) in group.iter_mut().enumerate().filter(|g| *g.1 == NONE) {
        let near = ties(i).filter(|&(j, v)| strong(i, j, v) && first[j as usize] != NONE);
        if let Some((j, _)) = near.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())) {
            *group = first[j as usize];
        }
    }
    // What is tied to no group makes some of its own.
    for i in 0..n {
        if group[i] == NONE && ties(i).any(|(j, v)| strong(i, j, v)) {
            group[i] = count;
            for (j, v) in ties(i) {
                if strong(i, j, v) && group[j as usize] == NONE {
                    group[j as usize] = count;
                }
            }
            count += 1;
        }
    }
    (group, count as usize)
}
