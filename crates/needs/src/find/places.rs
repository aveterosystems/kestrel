//! What belongs at an edge of the board, and which parts get hot.

use super::{
    Finder,
    stages::{Stage, StageKind},
};
use crate::circuit::{Circuit, Sort};
use crate::{Ask, Kind, Sure};

/// A part that gets hot, by its place in the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Hot {
    pub part: usize,
    pub reason: String,
}

/// Connectors that a cable or a plug goes into from the side, as their names have it.
const FROM_THE_SIDE: &[&str] = &[
    "usb",
    "hdmi",
    "displayport",
    "rj45",
    "rj11",
    "ethernet",
    "jack",
    "dc-in",
    "dc-0",
    "dsub",
    "dsub-",
    "horizontal",
    "db9",
    "db25",
    "jst_ph_s",
    "jst_sh_s",
    "jst_gh_s",
    "jst_xh_s",
    "jst_zh_s",
    "terminalblock",
    "altech",
    "phoenix",
    "sma_",
    "edgemount",
    "microsd",
    "sd_card",
    "edac",
    "molex_picoblade_53261",
    "right_angle",
    "angled",
];

/// The same for buttons and switches. C&K makes the PCM12 only with its slider at the side.
const SIDE_SWITCHES: &[&str] = &["angle", "horizontal", "side", "pcm12"];

/// Packages with a tab that leads heat into the board.
const WITH_TAB: &[&str] = &[
    "to-220", "to-252", "to-263", "to-247", "to-268", "sot-223", "dpak", "ddpak", "sot-89",
];

impl Finder<'_> {
    pub(super) fn edges(&mut self) {
        let connectors = self.circuit.all(Sort::Connector);
        let connectors = connectors.filter(|&p| is_from_the_side(self.circuit, p));
        let buttons = self.circuit.all(Sort::Button).chain(self.circuit.all(Sort::Led));
        let buttons = buttons.filter(|&p| says(self.circuit, p, SIDE_SWITCHES));
        let found: Vec<(usize, &str)> = connectors
            .map(|p| (p, "is plugged into from the side"))
            .chain(buttons.map(|p| (p, "is used from the side")))
            .collect();
        for (part, why) in found {
            let ask = Ask::Edge {
                part: self.circuit.id(part),
            };
            let reason = format!("{} {why}.", self.circuit.name(part));
            self.found(Kind::Edge, ask, reason, Sure::Likely, None);
        }
    }
}

/// Whether a cable or a plug goes into a connector from the side.
pub(super) fn is_from_the_side(circuit: &Circuit, connector: usize) -> bool {
    says(circuit, connector, FROM_THE_SIDE)
}

fn says(circuit: &Circuit, part: usize, names: &[&str]) -> bool {
    names.iter().any(|name| circuit.part(part).about.contains(name))
}

/// Linear regulators, which turn the voltage they take off into heat, and parts in packages made for losing it.
pub(super) fn hot(circuit: &Circuit, stages: &[Stage]) -> Vec<Hot> {
    let has_tab = |part: usize| says(circuit, part, WITH_TAB);
    let parts =
        (0..circuit.parts.len()).filter(|&p| matches!(circuit.sort(p), Sort::Chip | Sort::Transistor | Sort::Diode));
    let one = |part: usize| {
        let stage = stages.iter().find(|s| s.chip == part);
        let name = circuit.name(part);
        let reason = match stage {
            Some(stage) if stage.kind == StageKind::Linear => {
                let volts = |nets: &[ecad_model::NetId]| nets.first().and_then(|net| circuit.net(*net).volts);
                match (volts(&stage.inputs), volts(&stage.outputs)) {
                    (Some(from), Some(to)) if from > to => {
                        format!("{name} turns {:.1} V times its current into heat.", from - to)
                    }
                    _ => format!("{name} turns what it takes off the voltage into heat."),
                }
            }
            _ if has_tab(part) => format!("{name} is in a package with a tab for its heat."),
            _ => return None,
        };
        Some(Hot { part, reason })
    };
    parts.filter_map(one).collect()
}
