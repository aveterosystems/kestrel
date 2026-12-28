//! Voltages and currents at connectors, by the loads that the user or a document gives, and warnings of voltages that
//! are dangerous. An assumed figure isn't printed, as nobody could tell it from a rating.

use ecad_model::NetId;
use ecad_sim::{Demand, Loads};

use crate::circuit::{Circuit, Sort};

/// The most direct voltage that is safe to touch: ES1 of IEC 62368-1, 5.2.2.
const SAFE_VOLTS: f64 = 60.0;
/// The same for mains and other alternating voltages, as the effective value.
const SAFE_VOLTS_AC: f64 = 30.0;

/// What a connector is meant for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rating {
    volts: Option<f64>,
    amps: Option<f64>,
}

impl Rating {
    pub fn in_words(&self) -> String {
        let volts = self.volts.map(|volts| format!("{}V", short(volts)));
        let amps = self.amps.map(|amps| match amps < 1.0 {
            true => format!("{}mA MAX", short(amps * 1000.0)),
            false => format!("{}A MAX", short(amps)),
        });
        volts.into_iter().chain(amps).collect::<Vec<_>>().join(" ")
    }
}

/// What a rating adds to a function, which may say the voltage itself.
pub(super) fn beside(rating: Option<Rating>, function: &str) -> Option<String> {
    let mut rating = rating?;
    let says_volts = function.split_whitespace().any(|word| {
        let word = word.to_uppercase();
        word.starts_with(|c: char| c.is_ascii_digit() || c == '+') && word.contains('V')
    });
    if says_volts {
        rating.volts = None;
    }
    Some(rating.in_words()).filter(|words| !words.is_empty())
}

impl Circuit<'_> {
    pub(super) fn rating(&self, part: usize, loads: &Loads) -> Option<Rating> {
        if self.sort(part) != Sort::Connector {
            return None;
        }
        let name = self.name(part);
        let feeds = |net: &str| {
            let all = loads.sources.iter().filter(|s| s.volts > 0.0 && !s.basis.is_assumed());
            let volts = all.filter(|s| s.from.net == net).map(|s| s.volts);
            volts.fold(None, |most: Option<f64>, volts| {
                Some(most.map_or(volts, |most| most.max(volts)))
            })
        };
        let own = loads
            .sources
            .iter()
            .filter(|s| s.from.part == name)
            .map(|s| &s.from.net);
        let taken = loads
            .loads
            .iter()
            .filter(|l| l.from.part == name && !l.basis.is_assumed());
        let taken: Vec<(&String, f64)> = taken
            .filter_map(|load| match load.draws {
                Demand::Amps(amps) if amps > 0.0 => Some((&load.from.net, amps)),
                _ => None,
            })
            .collect();
        let nets = own.chain(taken.iter().map(|(net, _)| *net));
        let rating = Rating {
            volts: nets.filter_map(|net| feeds(net)).reduce(f64::max),
            amps: taken.iter().map(|(_, amps)| *amps).reduce(f64::max),
        };
        (rating.volts.is_some() || rating.amps.is_some()).then_some(rating)
    }

    /// The warning for a connector with a voltage that is dangerous, by the loads or by the name of its net.
    pub(super) fn danger(&self, part: usize, loads: &Loads) -> Option<String> {
        if self.sort(part) != Sort::Connector {
            return None;
        }
        let dangers = |net: NetId| {
            let name = self.board.nets.get(net.0 as usize).map_or("", |net| &net.name);
            let short = &self.net(net).short;
            let sources = loads
                .sources
                .iter()
                .filter(|s| s.from.net == name || s.from.net == *short);
            let named = volts_in(short).map(|volts| (volts, short.ends_with("AC")));
            let all: Vec<(f64, bool)> = sources.map(|s| (s.volts.abs(), false)).chain(named).collect();
            all.into_iter()
                .filter(|(volts, is_ac)| *volts > if *is_ac { SAFE_VOLTS_AC } else { SAFE_VOLTS })
                .map(|(volts, _)| volts)
        };
        let most = self
            .part(part)
            .pins
            .iter()
            .flat_map(|pin| dangers(pin.net))
            .reduce(f64::max)?;
        Some(format!("DANGER {}V", short(most)))
    }
}

/// The voltage that a net such as `+400V` or `230VAC` is named for.
fn volts_in(name: &str) -> Option<f64> {
    let name = name.trim_start_matches(['+', '-']);
    let digits = name.len() - name.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = &name[digits..];
    let is_volts = matches!(rest, "V" | "VAC" | "VDC" | "V_AC" | "V_DC");
    is_volts.then(|| name[..digits].parse().ok()).flatten()
}

/// Up to two decimals, without zeros at the end.
fn short(figure: f64) -> String {
    let text = format!("{figure:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
