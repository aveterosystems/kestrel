//! Power nets on KiCad's demo boards. The currents are made up: the boards do not say.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;

use ecad_model::Board;
use ecad_sim::*;

/// A board of the corpus.
pub fn read(file: &str) -> Board {
    let corpus = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    let corpus = corpus.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"));
    let path = corpus.join("kicad/demos").join(file);
    let mut board = ecad_kicad::load_board(&path).unwrap().board;
    // One of the boards has vias with a hole of a hundred-thousandth of a millimetre.
    for v in Arc::make_mut(&mut board.vias).iter_mut().filter(|v| v.drill < 50_000) {
        v.drill = 200_000;
    }
    board
}

pub struct Case {
    pub name: &'static str,
    pub file: &'static str,
    pub setup: Setup,
}

fn pins(part: &str, net: &str) -> Pins {
    Pins {
        part: part.into(),
        net: net.into(),
        pads: vec![],
    }
}

fn case(
    name: &'static str,
    file: &'static str,
    net: &str,
    gnd: &str,
    source: &str,
    volts: f64,
    loads: &[(&str, f64)],
) -> Case {
    let sources = vec![Supply {
        name: source.into(),
        volts,
        from: pins(source, net),
        to: Some(pins(source, gnd)),
        ..Default::default()
    }];
    let loads = loads.iter().map(|&(part, amps)| Load {
        name: part.into(),
        draws: Demand::Amps(amps),
        from: pins(part, net),
        to: Some(pins(part, gnd)),
        ..Default::default()
    });
    // Every load turns a fifth of what it draws into heat, so that the boards stay cool enough
    // to be real.
    let parts = loads.clone().map(|l| PartHeat {
        watts: if let Demand::Amps(a) = l.draws {
            0.2 * a * volts
        } else {
            0.0
        },
        part: l.name,
        ..Default::default()
    });
    let setup = Setup {
        parts: parts.collect(),
        sources,
        loads: loads.collect(),
        ..Default::default()
    };
    Case { name, file, setup }
}

pub fn all() -> Vec<Case> {
    vec![
        case(
            "stickhub +5V",
            "stickhub/StickHub.kicad_pcb",
            "+5V",
            "GND",
            "J8",
            5.0,
            &[("J2", 0.5), ("J5", 0.5), ("U2", 0.2)],
        ),
        case(
            "royalblue VDD",
            "royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb",
            "VDD",
            "GND",
            "J1",
            3.3,
            &[("U1", 0.03), ("U4", 0.5)],
        ),
        case(
            "cm5 +5V",
            "cm5_minima/CM5_MINIMA_3.kicad_pcb",
            "+5V",
            "GND",
            "J101",
            5.0,
            &[("Module301", 4.0), ("U702", 1.0)],
        ),
        case(
            "video +5V",
            "video/video.kicad_pcb",
            "+5V",
            "GND",
            "BUS1",
            5.0,
            &[("U10", 1.0), ("U24", 0.5), ("U22", 0.5)],
        ),
        case(
            "jetson +3V3",
            "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_pcb",
            "+3V3",
            "GND",
            "U21",
            3.3,
            &[("J14", 2.0), ("U33", 0.5)],
        ),
        case(
            "vme-wren P1V8",
            "vme-wren/vme-wren.kicad_pcb",
            "P1V8",
            "GND",
            "IC30",
            1.8,
            &[("IC14", 5.0), ("IC60", 0.3)],
        ),
    ]
}
