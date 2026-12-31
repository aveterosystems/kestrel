//! What rough copper adds to the resistance and the inductance of its skin.
//!
//! The loss is Huray's: rough copper as balls on a flat face, each losing what a small ball of copper in the field
//! loses (Huray and others, *Impact of copper surface texture on loss: a model that works*, DesignCon 2010; Huray,
//! *The foundations of signal integrity*, Wiley 2009). The size and number of the balls follow from the ten-point
//! roughness Rz that foil makers give, by Simonovich's cannonball stack: 14 equal balls on a square tile of side 6r,
//! as high as a sawtooth of Rz from peak to peak (*Practical method for modeling conductor surface roughness using the
//! cannonball stack principle*, white paper 2.0, 2015, eqs. 4 to 7; DesignCon 2015).
//!
//! Huray's factor holds for the resistance only. The inductance grows by what Kramers and Kronig ask of that loss, so
//! the copper never answers before its signal: Dmitriev-Zdorov, Simonovich and Kochikov, *A causal conductor
//! roughness model and its effect on transmission line characteristics*, DesignCon 2018, eqs. (10) and (14), after
//! Bracken, *A causal Huray model for surface roughness*, DesignCon 2012.

use std::f64::consts::{PI, SQRT_2};

/// Huray's `3/2 · N · 4πr² / A_flat` for the 14 balls of the stack on their tile of `(6r)²`, which is 7π/3 whatever
/// their size. Rough copper loses at most `1 +` this times as much as smooth.
const BALLS: f64 = 1.5 * 14.0 * 4.0 * PI / 36.0;

/// What rough copper of ten-point roughness `rz` does to a smooth skin of this depth, both in metres: the factors on its
/// resistance and on its reactance. Smooth copper has both at 1.
pub(super) fn rough(rz: f64, depth: f64) -> (f64, f64) {
    if rz <= 0.0 {
        return (1.0, 1.0);
    }
    // The causal factor on the impedance of the skin is q / (1 + q), with q = (1 + j) r / δ. Its real part less its
    // imaginary part is Huray's 1 / (1 + δ/r + δ²/2r²), and their sum is what the reactance gets.
    let along = radius(rz) / depth;
    let (re, im) = divide((along, along), (1.0 + along, along));
    (1.0 + BALLS * (re - im), 1.0 + BALLS * (re + im))
}

/// The radius of the balls, from the height of the stack: a sawtooth of Rz from peak to peak is `Rz / 2√3` high by its
/// root mean square, and the stack is one ball and two pyramids of side `2r`, so `2r (1 + √2)` (Simonovich 2015).
pub(super) fn radius(rz: f64) -> f64 {
    rz / (2.0 * 3f64.sqrt()) / (2.0 * (1.0 + SQRT_2))
}

/// One complex number over another, as real and imaginary parts.
fn divide((a, b): (f64, f64), (c, d): (f64, f64)) -> (f64, f64) {
    let size = c * c + d * d;
    ((a * c + b * d) / size, (b * c - a * d) / size)
}
