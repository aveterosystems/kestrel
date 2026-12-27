//! Which figure of the loads is meant, by the names that a setup keeps them under.

use ecad_nets::net_short;
use ecad_sim::{Basis, Demand, Setup};

use crate::words::trimmed;

/// One figure among the loads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    /// The voltage of a net, by its whole name, and the part that feeds it.
    Supply(String),
    /// What a part takes from a net.
    Load { part: String, net: String },
    /// The heat a part gives off.
    Heat(String),
}

impl Subject {
    /// All that a setup has a figure for.
    pub fn all(setup: &Setup) -> Vec<Self> {
        let sources = setup.sources.iter().map(|s| Self::Supply(s.from.net.clone()));
        let loads = setup.loads.iter().map(|l| Self::Load {
            part: l.from.part.clone(),
            net: l.from.net.clone(),
        });
        let parts = setup.parts.iter().map(|p| Self::Heat(p.part.clone()));
        sources.chain(loads).chain(parts).collect()
    }

    /// Where its figure is from. `None` when there is none.
    pub fn basis<'a>(&self, setup: &'a Setup) -> Option<&'a Basis> {
        match self {
            Self::Supply(net) => setup.sources.iter().find(|s| s.from.net == *net).map(|s| &s.basis),
            Self::Load { part, net } => {
                let mut loads = setup.loads.iter();
                let load = loads.find(|l| l.from.part == *part && l.from.net == *net);
                load.map(|l| &l.basis)
            }
            Self::Heat(part) => setup.parts.iter().find(|p| p.part == *part).map(|p| &p.basis),
        }
    }

    /// Says where its figure is from. Nothing is done when there is none.
    pub fn set_basis(&self, setup: &mut Setup, basis: Basis) {
        let found = match self {
            Self::Supply(net) => {
                let mut sources = setup.sources.iter_mut();
                sources.find(|s| s.from.net == *net).map(|s| &mut s.basis)
            }
            Self::Load { part, net } => {
                let mut loads = setup.loads.iter_mut();
                let load = loads.find(|l| l.from.part == *part && l.from.net == *net);
                load.map(|l| &mut l.basis)
            }
            Self::Heat(part) => setup.parts.iter_mut().find(|p| p.part == *part).map(|p| &mut p.basis),
        };
        if let Some(found) = found {
            *found = basis;
        }
    }

    /// The figure itself, such as "5 V from J1", "0.5 A" or "1.2 W".
    pub fn figure(&self, setup: &Setup) -> Option<String> {
        let digits = |figure: f64| trimmed(figure, 4);
        match self {
            Self::Supply(net) => {
                let supply = setup.sources.iter().find(|s| s.from.net == *net)?;
                Some(format!("{} V from {}", digits(supply.volts), supply.from.part))
            }
            Self::Load { part, net } => {
                let mut loads = setup.loads.iter();
                let load = loads.find(|l| l.from.part == *part && l.from.net == *net)?;
                Some(match load.draws {
                    Demand::Amps(amps) => format!("{} A", digits(amps)),
                    Demand::Watts(watts) => format!("{} W", digits(watts)),
                })
            }
            Self::Heat(part) => {
                let warm = setup.parts.iter().find(|p| p.part == *part)?;
                Some(format!("{} W", digits(warm.watts)))
            }
        }
    }

    /// Such as "supply of +5V", "U1 on +3V3" or "heat of U1".
    pub fn in_words(&self) -> String {
        match self {
            Self::Supply(net) => format!("supply of {}", net_short(net)),
            Self::Load { part, net } => format!("{part} on {}", net_short(net)),
            Self::Heat(part) => format!("heat of {part}"),
        }
    }
}
