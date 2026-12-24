//! Sparse matrices, kept row by row.

use rayon::prelude::*;

use super::parallel::CHUNK;

/// Row, column and value.
pub(crate) type Entry = (u32, u32, f64);

/// A matrix without its zeros: where each row starts, and the column and value of each entry.
#[derive(Clone, Debug, Default)]
pub(crate) struct Csr<T> {
    pub ptr: Vec<u32>,
    pub col: Vec<u32>,
    pub val: Vec<T>,
}

impl<T: Copy + Send + Sync> Csr<T> {
    pub(crate) fn rows(&self) -> usize {
        self.ptr.len().saturating_sub(1)
    }

    pub(crate) fn row(&self, i: usize) -> impl Iterator<Item = (u32, T)> + '_ {
        let span = self.ptr[i] as usize..self.ptr[i + 1] as usize;
        self.col[span.clone()]
            .iter()
            .copied()
            .zip(self.val[span].iter().copied())
    }

    /// Builds from rows made in parallel, `chunk` rows at a time.
    pub(super) fn from_rows(rows: usize, make: impl Fn(std::ops::Range<usize>, &mut Rows<T>) + Sync) -> Self {
        let parts: Vec<Rows<T>> = (0..rows.div_ceil(CHUNK))
            .into_par_iter()
            .map(|c| {
                let mut out = Rows::default();
                make(c * CHUNK..((c + 1) * CHUNK).min(rows), &mut out);
                out
            })
            .collect();
        let total = parts.iter().map(|p| p.col.len()).sum();
        let mut out = Self {
            ptr: Vec::with_capacity(rows + 1),
            col: Vec::with_capacity(total),
            val: Vec::with_capacity(total),
        };
        out.ptr.push(0);
        for p in parts {
            let base = out.col.len() as u32;
            out.ptr.extend(p.ends.iter().map(|e| base + e));
            out.col.extend(p.col);
            out.val.extend(p.val);
        }
        out
    }

    pub(super) fn transposed(&self, cols: usize) -> Self {
        let mut ptr = vec![0u32; cols + 1];
        self.col.iter().for_each(|&c| ptr[c as usize + 1] += 1);
        for i in 0..cols {
            ptr[i + 1] += ptr[i];
        }
        let mut next = ptr.clone();
        let mut col = vec![0u32; self.col.len()];
        let mut val = self.val.clone();
        for i in 0..self.rows() {
            for (c, v) in self.row(i) {
                let at = &mut next[c as usize];
                col[*at as usize] = i as u32;
                val[*at as usize] = v;
                *at += 1;
            }
        }
        Self { ptr, col, val }
    }
}

/// Some rows of a matrix that is being built.
pub(super) struct Rows<T> {
    /// Where each row ends in the other two.
    ends: Vec<u32>,
    col: Vec<u32>,
    val: Vec<T>,
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Self {
            ends: vec![],
            col: vec![],
            val: vec![],
        }
    }
}

impl Csr<f64> {
    /// Adds up entries given in any order, sorted by column in each row.
    pub(crate) fn from_entries(rows: usize, entries: &[Entry]) -> Self {
        let mut ptr = vec![0u32; rows + 1];
        entries.iter().for_each(|e| ptr[e.0 as usize + 1] += 1);
        for i in 0..rows {
            ptr[i + 1] += ptr[i];
        }
        let mut next = ptr.clone();
        let mut sorted = vec![(0u32, 0.0); entries.len()];
        for &(r, c, v) in entries {
            sorted[next[r as usize] as usize] = (c, v);
            next[r as usize] += 1;
        }
        Self::from_rows(rows, |range, out| {
            let mut row = Vec::new();
            for i in range {
                row.clear();
                row.extend_from_slice(&sorted[ptr[i] as usize..ptr[i + 1] as usize]);
                push_row(&mut row, out);
            }
        })
    }

    /// Puts matrices down the diagonal, each with its first row, and adds loose entries on top.
    pub(crate) fn stacked(rows: usize, blocks: &[(usize, Csr<f64>)], loose: &[Entry]) -> Self {
        let loose = Self::from_entries(rows, loose);
        Self::from_rows(rows, |range, out| {
            let mut row = Vec::new();
            for i in range {
                row.clear();
                let b = blocks.partition_point(|(first, _)| *first <= i);
                if let Some((first, m)) = b.checked_sub(1).map(|b| &blocks[b])
                    && i - first < m.rows()
                {
                    row.extend(m.row(i - first).map(|(c, v)| (c + *first as u32, v)));
                }
                row.extend(loose.row(i));
                push_row(&mut row, out);
            }
        })
    }

    pub(crate) fn add_diagonal(&mut self, i: usize, v: f64) {
        let span = self.ptr[i] as usize..self.ptr[i + 1] as usize;
        if let Ok(at) = self.col[span.clone()].binary_search(&(i as u32)) {
            self.val[span.start + at] += v;
        }
    }

    pub(crate) fn diagonal(&self) -> Vec<f64> {
        (0..self.rows())
            .map(|i| self.row(i).filter(|e| e.0 as usize == i).map(|e| e.1).sum())
            .collect()
    }

    pub(super) fn times(&self, other: &Self, cols: usize) -> Self {
        Self::from_rows(self.rows(), |range, out| {
            let mut place = vec![u32::MAX; cols];
            let mut row: Vec<(u32, f64)> = Vec::new();
            for i in range {
                row.clear();
                for (k, a) in self.row(i) {
                    for (j, b) in other.row(k as usize) {
                        let at = &mut place[j as usize];
                        if *at == u32::MAX {
                            *at = row.len() as u32;
                            row.push((j, 0.0));
                        }
                        row[*at as usize].1 += a * b;
                    }
                }
                row.iter().for_each(|e| place[e.0 as usize] = u32::MAX);
                out.col.extend(row.iter().map(|e| e.0));
                out.val.extend(row.iter().map(|e| e.1));
                out.ends.push(out.col.len() as u32);
            }
        })
    }

    pub(super) fn short(&self) -> Csr<f32> {
        Csr {
            ptr: self.ptr.clone(),
            col: self.col.clone(),
            val: self.val.iter().map(|&v| v as f32).collect(),
        }
    }
}

/// Ends a row with these entries, sorted and with those of one column added up.
pub(super) fn push_row(row: &mut [(u32, f64)], out: &mut Rows<f64>) {
    row.sort_unstable_by_key(|e| e.0);
    let mut last = u32::MAX;
    for &(c, v) in row.iter() {
        match out.val.last_mut() {
            Some(sum) if c == last => *sum += v,
            _ => {
                out.col.push(c);
                out.val.push(v);
                last = c;
            }
        }
    }
    out.ends.push(out.col.len() as u32);
}
