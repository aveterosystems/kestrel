//! Copper of no net. It is solved as a track at a voltage of its own, and then held at no charge in all, which is the
//! Schur complement of its rows and columns (Paul, *Analysis of Multiconductor Transmission Lines*, 2nd ed., 2008, on
//! conductors that carry no net charge). In air the same gives the inductance with no net current on it, as
//! `L = μ₀ε₀ C₀⁻¹` and the inverse of a Schur complement is the block of the inverse.

use super::dense::Square;
use super::field::{Crowding, Field};

/// The field of the first `tracks` conductors, with the others floating. `None` when the floating copper's own
/// capacitance cannot be inverted.
pub(super) fn without_charge(field: Field, tracks: usize) -> Option<Field> {
    if field.capacitance.size == tracks {
        return Some(field);
    }
    let held = Held::new(&field.capacitance, tracks)?;
    let in_air = Held::new(&field.in_air, tracks)?;
    Some(Field {
        capacitance: held.reduced(&field.capacitance),
        in_air: in_air.reduced(&field.in_air),
        leakage: held.reduced(&field.leakage),
        dispersion: held.reduced(&field.dispersion),
        // The skin currents for a current on each track already leave the floating copper with no charge, so the
        // tracks' block is all there is to keep.
        crowding: field
            .crowding
            .into_iter()
            .map(|c| Crowding {
                shape: block(&c.shape, tracks),
                ..c
            })
            .collect(),
    })
}

/// What the floating copper does for a unit voltage on each track: `X = C_ff⁻¹ C_fa`.
struct Held {
    tracks: usize,
    /// One row for each floating piece, one column for each track.
    voltages: Vec<Vec<f64>>,
}

impl Held {
    fn new(matrix: &Square, tracks: usize) -> Option<Self> {
        let loose = matrix.size - tracks;
        let own = Square::from_fn(loose, |k, l| matrix.at(tracks + k, tracks + l)).inverse()?;
        let voltages = (0..loose)
            .map(|k| {
                let row = |j: usize| (0..loose).map(|l| own.at(k, l) * matrix.at(tracks + l, j)).sum();
                (0..tracks).map(row).collect()
            })
            .collect();
        Some(Self { tracks, voltages })
    }

    /// `M_aa − M_af X − Xᵀ M_fa + Xᵀ M_ff X`. Of the matrix `X` was made from this is `C_aa − C_af C_ff⁻¹ C_fa`, and of
    /// its change with any figure it is the change of that, as `X` is where the charge on the floating copper is nought.
    fn reduced(&self, matrix: &Square) -> Square {
        let (n, x) = (self.tracks, &self.voltages);
        let loose = 0..x.len();
        Square::from_fn(n, |i, j| {
            let across: f64 = loose
                .clone()
                .map(|k| matrix.at(i, n + k) * x[k][j] + x[k][i] * matrix.at(n + k, j))
                .sum();
            let inside: f64 = loose
                .clone()
                .flat_map(|k| loose.clone().map(move |l| (k, l)))
                .map(|(k, l)| x[k][i] * matrix.at(n + k, n + l) * x[l][j])
                .sum();
            matrix.at(i, j) - across + inside
        })
        .symmetric()
    }
}

fn block(matrix: &Square, tracks: usize) -> Square {
    Square::from_fn(tracks, |i, j| matrix.at(i, j))
}
