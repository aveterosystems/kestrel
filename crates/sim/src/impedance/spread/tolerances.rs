//! How far each input of a line may come out of the press different from the stackup, as makers publish it.

/// What goes into a line and is never made exactly as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    /// Of every sheet of insulation.
    Height,
    /// Of every sheet of insulation.
    Permittivity,
    /// Of the tracks, after etching.
    Width,
    /// Of every copper layer, with the plating on outer ones.
    Copper,
    /// Of the solder mask.
    Mask,
}

impl Input {
    /// In the order the user reads them.
    pub const ALL: [Self; 5] = [Self::Height, Self::Permittivity, Self::Width, Self::Copper, Self::Mask];

    /// In words for the user.
    pub fn name(self) -> &'static str {
        match self {
            Self::Height => "Dielectric height",
            Self::Permittivity => "Dielectric constant",
            Self::Width => "Track width",
            Self::Copper => "Copper thickness",
            Self::Mask => "Mask thickness",
        }
    }

    /// Where the usual tolerance comes from, for the user.
    pub fn source(self) -> &'static str {
        match self {
            Self::Height => "Eurocircuits: ±10 % for FR-4 cores, prepreg alike",
            Self::Permittivity => "Isola 370HR: 0.02 for each % of resin. Aismalibar: resin ±2 %",
            Self::Width => "JLCPCB: ±20 %. IPC-6012 allows 20 % narrower",
            Self::Copper => "IPC-4562 via Eurocircuits: foil up to 10 % thin",
            Self::Mask => "JLCPCB: 13 to 15 µm over tracks, 20 to 30 µm beside them",
        }
    }

    pub(in crate::impedance) fn index(self) -> usize {
        Self::ALL.iter().position(|i| *i == self).unwrap_or(0)
    }
}

/// How far each input may be off either way, as a share of it. Each is taken as the limit that a capable process
/// keeps to, three standard deviations of a normal spread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerances {
    /// In the order of [`Input::ALL`].
    pub shares: [f64; 5],
}

impl Default for Tolerances {
    /// What the makers publish where the board's own maker is not known.
    fn default() -> Self {
        Self {
            // The dielectric constant follows the resin content: Isola's 370HR tables (revision E, 2020) give 0.018 to
            // 0.021 less at 1 GHz for each per cent more resin in 1080, 2116 and 7628, about 0.5 % of it, and
            // Aismalibar's FR-4 prepreg sheet DS_47 holds resin content to ±2 %.
            shares: [0.10, 0.01, 0.20, 0.10, 0.50],
        }
    }
}

impl Tolerances {
    /// The share one input may be off.
    pub fn of(&self, input: Input) -> f64 {
        self.shares[input.index()]
    }
}
