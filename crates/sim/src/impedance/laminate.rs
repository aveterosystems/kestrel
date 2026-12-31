//! A laminate's dielectric constant and loss at any frequency, by the wideband Debye model of Djordjevic, Biljic,
//! Likar-Smiljanic and Sarkar, *Wideband frequency-domain characterization of FR-4 and time-domain causality*, IEEE
//! Trans. EMC 43(4), 2001. Its real and imaginary parts belong together by Kramers and Kronig, so a line built on it
//! never answers before its signal.
//!
//! Ported from KiCad's `common/transline_calculations/dielectric_djordjevic_sarkar.cpp`, GPL-2.0-or-later.
//! Copyright The KiCad Developers, see AUTHORS.TXT for contributors.

/// The band over which the loss tangent is taken as flat, in hertz: 1 kHz to 1 THz, as in KiCad and scikit-rf.
const LOWEST: f64 = 1e3;
const HIGHEST: f64 = 1e12;

/// The frequency that figures without one are worked out at, and that KiCad gives a laminate whose file says none
/// (`board_stackup.cpp`).
pub(super) const REFERENCE: f64 = 1e9;

/// A laminate fitted to its dielectric constant and loss tangent at one frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Laminate {
    /// The dielectric constant far above the band.
    far: f64,
    /// How much it grows for each neper the band spreads, `m` in the paper.
    pub slope: f64,
}

impl Laminate {
    /// `None` where the frequency is outside the band, or without loss, where the constant does not change.
    pub fn fit(permittivity: f64, loss_tangent: f64, hertz: f64) -> Option<Self> {
        if !(LOWEST..=HIGHEST).contains(&hertz) || loss_tangent <= 0.0 {
            return None;
        }
        let (real, imaginary) = spread(hertz);
        // Djordjevic and others 2001, eqs. (9) to (11), as KiCad and scikit-rf have them.
        Some(Self {
            far: permittivity * (1.0 + loss_tangent * real / imaginary),
            slope: -loss_tangent * permittivity / imaginary,
        })
    }

    /// The dielectric constant and the loss part of it, ε′ and ε″ with ε = ε′ − jε″.
    pub fn at(&self, hertz: f64) -> (f64, f64) {
        let (real, imaginary) = spread(hertz);
        // Djordjevic and others 2001, eq. (8).
        (self.far + self.slope * real, -self.slope * imaginary)
    }
}

/// The natural logarithm of (f₂ + jf) / (f₁ + jf), as its real and imaginary parts.
pub(super) fn spread(hertz: f64) -> (f64, f64) {
    let real = ((HIGHEST * HIGHEST + hertz * hertz) / (LOWEST * LOWEST + hertz * hertz)).ln() / 2.0;
    (real, hertz.atan2(HIGHEST) - hertz.atan2(LOWEST))
}
