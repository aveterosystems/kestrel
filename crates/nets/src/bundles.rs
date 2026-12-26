//! Nets that belong together by their names, such as those of a memory bus or of one serial port.
//!
//! A schematic seldom draws them as a bus, so only what people call them tells: `SPI.MISO` and `SPI.SCK`, `CAN_TX` and
//! `CAN_RX`, or `D0` to `D7`.

use std::collections::BTreeMap;

use ecad_text::unescape;

/// Nets with the same start to their names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bundle {
    /// The start they share, or `D[0..7]` for numbered ones.
    pub name: String,
    /// The place of each net in the list that was given, and what its name adds to that of the bundle.
    pub members: Vec<(usize, String)>,
}

/// The fewest nets that make a bundle, by how clearly their names say so. KiCad itself puts the point into the names of
/// a bus, while an underscore or a number can be there for any reason.
const WITH_POINT: usize = 2;
const WITH_LINE: usize = 3;
const NUMBERED: usize = 4;

/// Whether a point ends the start of any of them, and the members as in [`Bundle::members`].
type Started = (bool, Vec<(usize, String)>);

/// The bundles among nets with these names, as KiCad writes them, by the names of the bundles. Every net is in one at
/// most, and keeps its order there.
pub fn bundles(names: &[&str]) -> Vec<Bundle> {
    let locals: Vec<String> = names.iter().map(|name| local(name)).collect();
    let mut started: BTreeMap<&str, Started> = BTreeMap::new();
    for (i, name) in locals.iter().enumerate() {
        if let Some(start) = start_of(name) {
            let (has_point, members) = started.entry(start.name).or_default();
            *has_point |= start.has_point;
            members.push((i, start.rest));
        }
    }
    started.retain(|_, (has_point, members)| members.len() >= if *has_point { WITH_POINT } else { WITH_LINE });
    let mut is_taken = vec![false; names.len()];
    for (i, _) in started.values().flat_map(|(_, members)| members) {
        is_taken[*i] = true;
    }
    let mut numbered: BTreeMap<&str, Vec<(u32, usize)>> = BTreeMap::new();
    for (i, name) in locals.iter().enumerate().filter(|(i, _)| !is_taken[*i]) {
        if let Some((stem, number)) = number_of(name) {
            numbered.entry(stem).or_default().push((number, i));
        }
    }
    numbered.retain(|_, members| members.len() >= NUMBERED);
    let numbered = numbered.into_iter().map(|(stem, members)| {
        let numbers = || members.iter().map(|m| m.0);
        let (low, high) = (numbers().min().unwrap_or(0), numbers().max().unwrap_or(0));
        Bundle {
            name: format!("{stem}[{low}..{high}]"),
            members: members.into_iter().map(|(_, i)| (i, locals[i].clone())).collect(),
        }
    });
    let started = started.into_iter().map(|(name, (_, members))| Bundle {
        name: name.to_owned(),
        members,
    });
    started.chain(numbered).collect()
}

/// A name without the sheets it is on. Empty for a net that nobody named.
fn local(name: &str) -> String {
    if name.starts_with("Net-(") || name.starts_with("unconnected-(") {
        return String::new();
    }
    unescape(name.rsplit('/').next().unwrap_or(name))
}

struct Start<'a> {
    name: &'a str,
    /// Without the start, and with the bar that was over all of the name.
    rest: String,
    has_point: bool,
}

/// What stands before the first point, or else before the first underscore.
fn start_of(name: &str) -> Option<Start<'_>> {
    let barred = name
        .strip_prefix("~{")
        .and_then(|n| n.strip_suffix('}'))
        .filter(|n| !n.contains(['{', '}']));
    let inside = barred.unwrap_or(name);
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    // The point in `3.3V` is part of a number.
    let point = inside.match_indices('.').map(|(at, _)| at).find(|&at| {
        !(digit(inside[..at].chars().next_back()) && digit(inside[at + 1..].chars().next())) && is_whole(&inside[..at])
    });
    // The underscore in `V_{AON}` only lowers what follows.
    let line = || {
        inside
            .match_indices('_')
            .map(|(at, _)| at)
            .find(|&at| !inside[at + 1..].starts_with('{') && is_whole(&inside[..at]))
    };
    let at = point.or_else(line)?;
    let (start, rest) = (&inside[..at], &inside[at + 1..]);
    let has_letter = start.contains(|c: char| c.is_ascii_alphabetic());
    let is_word = has_letter && start.starts_with(|c: char| c.is_ascii_alphanumeric()) && !rest.is_empty();
    is_word.then(|| Start {
        name: start,
        rest: barred.map_or_else(|| rest.to_owned(), |_| format!("~{{{rest}}}")),
        has_point: point.is_some(),
    })
}

/// Whether every bracket of KiCad's marks that opens in a text also closes there.
fn is_whole(text: &str) -> bool {
    text.matches('{').count() == text.matches('}').count()
}

/// `D` and 7 for `D7`.
fn number_of(name: &str) -> Option<(&str, u32)> {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = name[stem.len()..].parse().ok()?;
    stem.starts_with(|c: char| c.is_ascii_alphabetic())
        .then_some((stem, number))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str]) -> Vec<(String, Vec<String>)> {
        let own = |b: Bundle| (b.name, b.members.into_iter().map(|m| m.1).collect());
        bundles(names).into_iter().map(own).collect()
    }

    fn bundle(name: &str, members: &[&str]) -> (String, Vec<String>) {
        (name.to_owned(), members.iter().map(|m| (*m).to_owned()).collect())
    }

    #[test]
    fn nets_of_real_boards_come_together_by_their_names() {
        // From KiCad's demos: a Feather board, a Jetson baseboard, a VME card and a video card.
        assert_eq!(
            found(&[
                "/Connectors/I2C.SCL",
                "/Connectors/I2C.SDA",
                "/Connectors/ENABLE",
                "GND"
            ]),
            [bundle("I2C", &["SCL", "SDA"])]
        );
        assert_eq!(
            found(&[
                "/M.2/PCIe_{C5x4}.TX0+",
                "/M.2/PCIe_{C5x4}.TX0-",
                "/Expansion connector/SPI2.~{CS0}",
                "/Expansion connector/SPI2.MOSI",
                "/USB Debug, PD/FTDI_CBUS3{slash}SCL",
                "/USB Debug, PD/FTDI_LED_RX",
                "/USB Debug, PD/~{FTDI_RESET}",
            ]),
            [
                bundle("FTDI", &["CBUS3/SCL", "LED_RX", "~{RESET}"]),
                bundle("PCIe_{C5x4}", &["TX0+", "TX0-"]),
                bundle("SPI2", &["~{CS0}", "MOSI"]),
            ]
        );
        assert_eq!(
            found(&[
                "/DQ0",
                "/DQ1",
                "/DQ2",
                "/DQ10",
                "/CAS2-",
                "/buspci.sch/P_AD1",
                "/TVI0",
                "/TVI1"
            ]),
            [bundle("DQ[0..10]", &["DQ0", "DQ1", "DQ2", "DQ10"])]
        );
        assert_eq!(
            found(&["/DCDC/5V_BOOT", "/DCDC/5V_FB", "/DCDC/5V_SW", "+5V"]),
            [bundle("5V", &["BOOT", "FB", "SW"])]
        );
    }

    #[test]
    fn names_that_only_look_alike_stay_apart() {
        // A voltage, a lowered letter, two of a kind, and names that KiCad made up.
        for names in [
            &["+3.3V", "+3.8V", "3.3V", "3.8V"][..],
            &["V_{A}", "V_{B}", "V_{C}"],
            &["EN_A", "EN_B", "LED1", "LED2", "LED3"],
            &["Net-(U1-P1.00{slash}XL1)", "Net-(U1-P1.01{slash}XL2)"],
            &["unconnected-(J1-Pin_3-Pad3)", "unconnected-(J1-Pin_4-Pad4)"],
            &["", "/", "_", ".", "A.", "A."],
        ] {
            assert_eq!(found(names), [], "{names:?}");
        }
    }
}
