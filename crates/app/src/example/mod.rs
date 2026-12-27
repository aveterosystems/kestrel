//! A design for timing the window and testing it: a small board of eight layers with its schematic. It is made here
//! rather than read from a file, so that neither needs one.
//!
//! - `parts`: the table of parts and what their pins join
//! - `board`: the board, put together from `layers`, `footprints` (its parts) and `copper` (what joins them)
//! - `schematic`: the same parts and nets as sheets

mod board;
mod copper;
mod footprints;
mod layers;
mod parts;
mod schematic;

use std::sync::Arc;

use ecad_actions::loads::Supplies;
use ecad_model::*;
use ecad_needs::Rail;
use ecad_sim::{Demand, Setup};

use crate::{
    design::Design,
    example::{board::build, copper::line},
};

pub(crate) fn design() -> Design {
    let (board, schematic) = build();
    let mut d = Design::new(board, schematic);
    let mut setup = Setup::default();
    let mut s = Supplies {
        board: &d.board,
        schematic: &d.schematic,
        setup: &mut setup,
    };
    let part = |name: &str| d.facts.part_of.get(name).copied();
    for (net, volts, from, loads) in SUPPLIES {
        let (Some(net), Some(from)) = (d.board.net(net), part(from)) else {
            continue;
        };
        s.feed(net, from, *volts);
        let rail = Rail {
            net,
            volts: Some(*volts),
            source: Some(from),
            loads: vec![],
        };
        for (name, amps) in *loads {
            if let Some(p) = part(name) {
                s.draw(&rail, p, Some(Demand::Amps(*amps)));
            }
        }
    }
    for (name, watts) in WARM {
        if let Some(p) = part(name) {
            s.warm(p, Some(*watts));
        }
    }
    d.set_up(setup);
    d
}

/// The same board with this many more nets and tracks, to see how the tables cope.
pub(crate) fn big(rows: u32) -> Design {
    let (mut board, schematic) = build();
    let first = board.nets.len() as u32;
    let nets = Arc::make_mut(&mut board.nets);
    nets.extend((0..rows).map(|i| Net {
        name: format!("/Bus/LANE{}.{i}", i % 64).into(),
        class: i % 3,
    }));
    Arc::make_mut(&mut board.tracks).extend((0..rows).map(|i| {
        let (x, y) = ((i * 7 % 5800) as f64 / 100., (i * 13 % 2200) as f64 / 100.);
        let long = 0.3 + (i % 90) as f64 / 10.;
        line(
            (x, y),
            (x + long, y),
            0.1 + (i % 5) as f64 * 0.05,
            LayerId((i % 8) as u8),
            NetId(first + i),
        )
    }));
    Design::new(board, schematic)
}

/// What feeds the example's power nets, and what each part takes from them in amperes.
type Supplied = (&'static str, f64, &'static str, &'static [(&'static str, f64)]);

const SUPPLIES: &[Supplied] = &[
    (
        "VDD",
        3.3,
        "L2",
        &[("U1", 0.18), ("U4", 0.025), ("U6", 0.01), ("J5", 0.1)],
    ),
    ("USB.VBUS", 5., "J3", &[("U2", 0.5), ("U5", 0.04)]),
];

/// What its parts give off, in watts.
const WARM: &[(&str, f64)] = &[("U1", 0.45), ("U2", 0.38), ("U5", 0.12), ("L2", 0.06)];
