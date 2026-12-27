//! Stackups that board makers build as their standard, so that a board can be ordered as it was drawn.
//!
//! Every figure is from the page of its maker, read on 2026-12-27. Two things aren't on all of them:
//!
//! - The loss tangent is on none of JLCPCB's, OSH Park's and AISLER's 0.8 mm page. It is the 0.02 that Multi-CB gives
//!   for all of its FR-4, and AISLER for its 6 and 8 layers.
//! - Solder mask is left as the board has it.

use ecad_model::Nm;

/// A stackup of a maker. Lengths are those after pressing.
#[derive(Debug, PartialEq)]
pub struct Standard {
    /// As the maker calls it, for the order.
    pub name: &'static str,
    pub maker: &'static str,
    /// The page the figures are from.
    pub page: &'static str,
    /// As the board is sold. The layers may add up to a little more or less.
    pub thickness: Nm,
    /// Of an outer and an inner layer.
    pub copper: (Nm, Nm),
    /// Between the copper layers, from the top to the middle of the board. The other half is the same.
    upper: &'static [Insulation],
}

/// What is between two copper layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Insulation {
    pub is_prepreg: bool,
    pub material: &'static str,
    pub thickness: Nm,
    pub permittivity: f64,
}

pub(super) const LOSS_TANGENT: f64 = 0.02;

const fn core(thickness: Nm, permittivity: f64) -> Insulation {
    Insulation {
        is_prepreg: false,
        material: "FR4",
        thickness,
        permittivity,
    }
}

const fn prepreg(material: &'static str, thickness: Nm, permittivity: f64) -> Insulation {
    Insulation {
        is_prepreg: true,
        material,
        thickness,
        permittivity,
    }
}

const JLCPCB: &str = "https://jlcpcb.com/impedance";
const MULTI_CB: &str = "https://multi-circuit-boards.eu/fileadmin/pdf/leiterplatten_lagenaufbau/Multi-CB_Definierter_Lagenaufbau_Impedanzen_en.pdf";
const AISLER: &str = "https://community.aisler.net/t/4-layers-0-8mm-35-m-stackup/5460";
const OSH_PARK: &str = "https://docs.oshpark.com/services/two-layer";

/// All of them. Of those that fit equally well the first is taken, which is what its maker builds unless asked for
/// another.
pub static STANDARDS: [Standard; 9] = [
    Standard {
        name: "OSH Park 2-layer",
        maker: "OSH Park",
        page: OSH_PARK,
        thickness: 1_600_000,
        copper: (35_600, 35_600),
        upper: &[core(1_524_000, 4.5)],
    },
    Standard {
        name: "JLC04161H-7628",
        maker: "JLCPCB",
        page: JLCPCB,
        thickness: 1_600_000,
        copper: (35_000, 15_200),
        upper: &[prepreg("7628", 210_400, 4.4), core(1_065_000, 4.6)],
    },
    Standard {
        name: "JLC04161H-3313",
        maker: "JLCPCB",
        page: JLCPCB,
        thickness: 1_600_000,
        copper: (35_000, 15_200),
        upper: &[prepreg("3313", 99_400, 4.1), core(1_265_000, 4.6)],
    },
    Standard {
        name: "Multi-CB 4L-01",
        maker: "Multi-CB",
        page: MULTI_CB,
        thickness: 1_600_000,
        copper: (35_000, 35_000),
        upper: &[prepreg("2x 1080", 140_000, 4.0), core(1_200_000, 4.6)],
    },
    Standard {
        name: "Multi-CB 4L-02",
        maker: "Multi-CB",
        page: MULTI_CB,
        thickness: 1_000_000,
        copper: (35_000, 35_000),
        upper: &[prepreg("2x 2116", 230_000, 4.25), core(400_000, 4.5)],
    },
    Standard {
        name: "AISLER 4L 0.8 mm",
        maker: "AISLER",
        page: AISLER,
        thickness: 800_000,
        copper: (35_000, 35_000),
        upper: &[prepreg("2x 1080", 140_000, 4.0), core(360_000, 4.5)],
    },
    Standard {
        name: "Multi-CB 6L-01",
        maker: "Multi-CB",
        page: MULTI_CB,
        thickness: 1_600_000,
        copper: (35_000, 35_000),
        upper: &[
            prepreg("2x 2116", 230_000, 4.25),
            core(300_000, 4.5),
            prepreg("3x 2116", 340_000, 4.25),
        ],
    },
    Standard {
        name: "JLC06161H-3313",
        maker: "JLCPCB",
        page: JLCPCB,
        thickness: 1_600_000,
        copper: (35_000, 15_200),
        upper: &[
            prepreg("3313", 99_400, 4.1),
            core(550_000, 4.6),
            prepreg("2116", 108_800, 4.16),
        ],
    },
    Standard {
        name: "Multi-CB 8L-01",
        maker: "Multi-CB",
        page: MULTI_CB,
        thickness: 1_700_000,
        copper: (35_000, 35_000),
        upper: &[
            prepreg("2x 1080", 140_000, 4.0),
            core(200_000, 4.4),
            prepreg("1080/2116/1080", 255_000, 4.1),
            core(200_000, 4.4),
        ],
    },
];

/// What is asked of a stackup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StackWish {
    /// How many copper layers.
    pub copper_layers: usize,
    /// As the board is sold.
    pub thickness: Nm,
    /// The copper outside and inside, where that matters.
    pub copper: (Option<Nm>, Option<Nm>),
}

impl Standard {
    pub fn copper_layers(&self) -> usize {
        self.upper.len() * 2
    }

    /// Between all copper layers, from the top down.
    pub fn insulation(&self) -> impl Iterator<Item = &Insulation> {
        self.upper.iter().chain(self.upper.iter().rev().skip(1))
    }

    /// The one that comes closest to what is asked, of `maker` if it has any. `None` when none has as many layers and is
    /// about as thick.
    pub fn closest(wish: &StackWish, maker: Option<&str>) -> Option<&'static Self> {
        let is_other = |asked: Option<Nm>, is: Nm| usize::from(asked.is_some_and(|asked| asked != is));
        let copper = |one: &Self| is_other(wish.copper.0, one.copper.0) + is_other(wish.copper.1, one.copper.1);
        let of_count = STANDARDS.iter().filter(|one| one.copper_layers() == wish.copper_layers);
        // The core of two layers is as thick as is asked for.
        let near = of_count.filter(|one| one.off(wish) * 10 <= wish.thickness || one.copper_layers() == 2);
        let is_others = |one: &Self| maker.is_some_and(|maker| maker != one.maker);
        near.min_by_key(|one| (is_others(one), one.off(wish), copper(one)))
    }

    fn off(&self, wish: &StackWish) -> Nm {
        (self.thickness - wish.thickness).abs()
    }
}
