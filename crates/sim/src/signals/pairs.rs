//! Which two nets make a differential pair.
//!
//! The names are matched as in KiCad's `pcbnew/drc/drc_engine.cpp` (`DRC_ENGINE::MatchDpSuffix`),
//! copyright (C) KiCad Developers, GPLv3 or later.

use ecad_model::{Board, NetId};

/// A net, or two that are driven against each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Signal {
    /// The positive one of a pair.
    pub net: NetId,
    /// The other one.
    pub partner: Option<NetId>,
}

impl Signal {
    /// A net with its partner, if its name has one that is on the board as well.
    pub fn of(board: &Board, net: NetId) -> Self {
        let name = board.nets.get(net.0 as usize).map_or("", |n| &n.name);
        let other = other_name(name).and_then(|(other, positive)| Some((board.net(&other)?, positive)));
        match other {
            Some((partner, true)) => Self {
                net,
                partner: Some(partner),
            },
            Some((positive, false)) => Self {
                net: positive,
                partner: Some(net),
            },
            None => Self { net, partner: None },
        }
    }

    /// Its net, or both of them.
    pub fn nets(self) -> impl Iterator<Item = NetId> {
        std::iter::once(self.net).chain(self.partner)
    }
}

/// The name of the other net of a pair, and whether the name given is that of the positive one.
pub(super) fn other_name(name: &str) -> Option<(String, bool)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_go_by_their_names_as_in_kicad() {
        for (name, other) in [
            ("USB_D+", Some(("USB_D-", true))),
            ("USB_D-", Some(("USB_D+", false))),
            ("/hdmi/TX0_P", Some(("/hdmi/TX0_N", true))),
            // Numbers may follow, and no underscore is asked for before the letter.
            ("LANE_P_12", Some(("LANE_N_12", true))),
            ("CLKN2", Some(("CLKP2", false))),
            ("DATA0", None),
            ("USB_DP_R", None),
            ("12_3", None),
            ("tx_p", None),
            ("", None),
            ("Ω+", Some(("Ω-", true))),
        ] {
            let other = other.map(|(o, p)| (o.to_owned(), p));
            assert_eq!(other_name(name), other, "{name}");
        }
    }
}
