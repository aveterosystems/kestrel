//! Three regulators, each on five boards that differ only in their copper.

mod drawing;

use crate::*;
use drawing::drawn;

/// Regulators heated by their own current until they shut down (TI, SLVAE85A). The boards are 3 × 3 inches with four
/// layers, 2 oz outside and 1 oz inside (page 2), and the copper is measured off the drawings on pages 14 to 28,
/// without the capacitors and the printed text. Table B-1 on page 29 has the power and the air at shut-down, and the
/// chip's temperature there as the point without power. The middle point of each row is used. The packages are those of
/// the data sheets of TPS745, TPS7B82-Q1 and TLV755P. The note leaves out the laminate and its thicknesses, which are
/// taken as 1.6 mm with planes 0.36 mm deep, and how the board lay.
#[test]
#[ignore = "slow"]
fn regulators_on_five_layouts() {
    let mut t = Table::new("TI SLVAE85A");
    for (package, points) in [
        (
            Package::Wson,
            [
                (0.51, 88., 175.),
                (1.14, 83., 178.),
                (1.49, 87., 178.),
                (1.73, 98., 179.),
                (1.64, 106., 177.),
            ],
        ),
        (
            Package::To252,
            [
                (1.0, 90., 182.),
                (1.95, 88., 178.),
                (3.01, 84., 180.),
                (3.51, 84., 178.),
                (3.62, 82., 177.),
            ],
        ),
        (
            Package::Sot23,
            [
                (0.39, 80., 165.),
                (0.49, 88., 164.),
                (0.53, 81., 163.),
                (0.69, 91., 166.),
                (0.76, 85., 164.),
            ],
        ),
    ] {
        for (layout, (watts, air, chip)) in LAYOUTS.into_iter().zip(points) {
            let b = drawn(package, layout);
            let (s, h) = warmed(&b, "U", watts, |s| {
                s.air.ambient_c = air;
                s.copper.plating_um = 17.0;
                for l in ["In1.Cu", "In2.Cu"] {
                    s.copper.thickness_um.insert(l.into(), 35.0);
                }
                let (board, case) = package.kelvin_per_watt();
                s.parts[0].junction_to_board = Some(board);
                s.parts[0].junction_to_case = Some(case);
            });
            t.row(
                &format!("{}, {}, {watts} W", package.name(), layout.name()),
                rise_in(&h, &s, h.parts[0].junction.unwrap() - air),
                chip - air,
            );
        }
    }
    t.finish();
}

#[derive(Clone, Copy, PartialEq)]
enum Package {
    Wson,
    To252,
    Sot23,
}

impl Package {
    fn name(self) -> &'static str {
        match self {
            Package::Wson => "WSON",
            Package::To252 => "TO-252",
            Package::Sot23 => "SOT-23",
        }
    }

    /// From the chip to the metal pad, or for SOT-23 to the board, and from the chip to the top.
    fn kelvin_per_watt(self) -> (f64, f64) {
        match self {
            Package::Wson => (20.8, 98.7),
            Package::To252 => (2.8, 39.9),
            Package::Sot23 => (64.4, 118.4),
        }
    }

    /// The height of the tracks for the input and the output, and their width.
    fn rail(self) -> (f64, f64) {
        match self {
            Package::Wson => (39.0, 0.84),
            Package::To252 => (42.4, 0.6),
            Package::Sot23 => (38.75, 0.7),
        }
    }

    /// The small ground patch under the part, on the boards that have one.
    fn patch(self) -> [f64; 4] {
        match self {
            Package::Wson | Package::Sot23 => [35.6, 33.8, 40.9, 42.7],
            Package::To252 => [35.6, 32.0, 41.4, 40.1],
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    TracksOnly,
    PlanesApart,
    PlaneJoined,
    Enhanced,
    AllCopper,
}

const LAYOUTS: [Layout; 5] = [
    Layout::TracksOnly,
    Layout::PlanesApart,
    Layout::PlaneJoined,
    Layout::Enhanced,
    Layout::AllCopper,
];

impl Layout {
    fn name(self) -> &'static str {
        match self {
            Layout::TracksOnly => "tracks only",
            Layout::PlanesApart => "planes not joined",
            Layout::PlaneJoined => "one plane joined",
            Layout::Enhanced => "copper around the part",
            Layout::AllCopper => "copper everywhere",
        }
    }
}
