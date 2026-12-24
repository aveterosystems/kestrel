//! Which nets are lines, and which two of them make a differential pair.
//!
//! The names are matched as in KiCad's `pcbnew/drc/drc_engine.cpp` (`DRC_ENGINE::MatchDpSuffix`),
//! copyright (C) KiCad Developers, GPLv3 or later.

use std::collections::{HashMap, HashSet};

use ecad_model::{NetId, TrackShape};
use ecad_sim::impedance::is_line;

use crate::{
    design::{Design, names::net_short},
    simulate::is_ground,
};

/// A net, or two that are driven against each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::simulate) struct Signal {
    /// The positive one of a pair.
    pub net: NetId,
    pub partner: Option<NetId>,
}

impl Signal {
    pub(in crate::simulate) fn nets(self) -> impl Iterator<Item = NetId> {
        std::iter::once(self.net).chain(self.partner)
    }
}

/// The name of the other net of a pair, and whether the name given is that of the positive one.
fn other_name(name: &str) -> Option<(String, bool)> {
    let counted = |c: char| c.is_ascii_digit() || c == '_';
    let (at, sign) = name.char_indices().rev().find(|(_, c)| !counted(*c))?;
    let (other, positive) = match sign {
        '+' => ('-', true),
        '-' => ('+', false),
        'P' => ('N', true),
        'N' => ('P', false),
        _ => return None,
    };
    // All four take one byte.
    Some((format!("{}{other}{}", &name[..at], &name[at + 1..]), positive))
}

/// A net with its partner, if its name has one that is on the board as well.
pub(in crate::simulate) fn signal_of(design: &Design, net: NetId) -> Signal {
    let name = design.board.nets.get(net.0 as usize).map_or("", |n| &n.name);
    let other = other_name(name).and_then(|(other, positive)| Some((design.board.net(&other)?, positive)));
    match other {
        Some((partner, true)) => Signal {
            net,
            partner: Some(partner),
        },
        Some((positive, false)) => Signal {
            net: positive,
            partner: Some(net),
        },
        None => Signal { net, partner: None },
    }
}

/// Every line on the board, pairs first and then the longest. `supplies` are left out.
pub(in crate::simulate) fn signals(design: &Design, supplies: &HashSet<NetId>) -> Vec<Signal> {
    let board = &design.board;
    let mut lengths: HashMap<NetId, f64> = HashMap::new();
    for track in board.tracks.iter().filter(|t| t.net != NetId::NONE) {
        *lengths.entry(track.net).or_default() += match &track.shape {
            TrackShape::Line { start, end } => start.distance(*end),
            TrackShape::Arc(arc) => arc.length(),
        };
    }
    let filled: HashSet<NetId> = board.zones.iter().map(|z| z.net).collect();
    let length = |n: &NetId| lengths.get(n).copied().unwrap_or(0.);
    let good = |n: &NetId| {
        let name = board.nets.get(n.0 as usize).map_or("", |net| &net.name);
        let used = !name.starts_with("unconnected-(");
        used && !supplies.contains(n) && !is_ground(name) && (!filled.contains(n) || is_line(board, *n))
    };
    let nets = lengths.keys().filter(|n| good(n));
    let found: HashSet<Signal> = nets.map(|n| signal_of(design, *n)).collect();
    let mut found: Vec<Signal> = found.into_iter().collect();
    found.sort_by(|a, b| {
        let key = |s: &Signal| (s.partner.is_none(), -s.nets().map(|n| length(&n)).sum::<f64>());
        let ((single, long), (other_single, other_long)) = (key(a), key(b));
        single
            .cmp(&other_single)
            .then(long.total_cmp(&other_long))
            .then(a.net.cmp(&b.net))
    });
    found
}

/// Such as "USB.D+ / D-" or "TX_P0 / N0".
pub(in crate::simulate) fn signal_name(design: &Design, signal: Signal) -> String {
    let short = |n: NetId| net_short(design.board.nets.get(n.0 as usize).map_or("", |n| &n.name));
    let name = short(signal.net);
    let Some(partner) = signal.partner.map(short) else {
        return name;
    };
    let same = name.chars().zip(partner.chars()).take_while(|(a, b)| a == b).count();
    let end: String = partner.chars().skip(same).collect();
    if !end.starts_with(['+', '-']) {
        return format!("{name} / {end}");
    }
    // The sign alone is hard to see, so the word before it comes along.
    let word = partner.rsplit(['.', '_', '/', ' ']).next().unwrap_or(&end);
    format!("{name} / {word}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_go_by_their_names_as_in_kicad() {
        for (name, other) in [
            ("USB_D+", Some(("USB_D-", true))),
            ("USB_D-", Some(("USB_D+", false))),
            ("/hdmi/TX0_P", Some(("/hdmi/TX0_N", true))),
            ("TX_N", Some(("TX_P", false))),
            // Numbers may follow, and no underscore is asked for before the letter.
            ("LANE_P_12", Some(("LANE_N_12", true))),
            ("CLKN2", Some(("CLKP2", false))),
            ("DATA0", None),
            ("USB_DP_R", None),
            ("tx_p", None),
            ("12_3", None),
            ("", None),
            ("Ω+", Some(("Ω-", true))),
        ] {
            let other = other.map(|(o, p)| (o.to_owned(), p));
            assert_eq!(other_name(name), other, "{name}");
        }
    }

    #[test]
    fn the_example_has_its_pair_first_and_no_supplies() {
        let design = crate::example::design();
        let net = |n: &str| design.board.net(n).unwrap();
        let vdd = HashSet::from([net("VDD")]);
        let all = signals(&design, &vdd);
        let usb = Signal {
            net: net("USB.D+"),
            partner: Some(net("USB.D-")),
        };
        assert_eq!(signal_of(&design, net("USB.D-")), usb);
        assert!(all.iter().take_while(|s| s.partner.is_some()).any(|s| *s == usb));
        assert_eq!(all.iter().filter(|s| s.nets().any(|n| n == usb.net)).count(), 1);
        for name in ["VDD", "GND"] {
            assert!(!all.iter().any(|s| s.net == net(name)), "{name}");
        }
        assert_eq!(signal_name(&design, usb), "USB.D+ / D-");
    }
}
