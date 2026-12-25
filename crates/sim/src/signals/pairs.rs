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
        let is_there = |(other, positive): (String, bool)| Some((board.net(&other)?, positive));
        let other = other_names(name).into_iter().find_map(is_there);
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

/// What the other net of a pair may be called, and whether the name given is that of the positive one.
///
/// Beyond KiCad's rule, DP goes with DM as well, and in a name that KiCad made up from a pin, such as
/// `Net-(U21-RXDP3)`, the pin's own name counts. Both are common on USB parts, and a half of a pair that is taken
/// for a signal of its own seems to lose many times what it does.
pub(super) fn other_names(name: &str) -> Vec<(String, bool)> {
    let made_up = name.starts_with("Net-(").then(|| name.strip_suffix(')')).flatten();
    let (name, end) = made_up.map_or((name, ""), |inside| (inside, ")"));
    let counted = |c: char| c.is_ascii_digit() || c == '_';
    let Some((at, sign)) = name.char_indices().rev().find(|(_, c)| !counted(*c)) else {
        return vec![];
    };
    let data = name[..at].ends_with('D');
    let (others, positive): (&[char], bool) = match sign {
        '+' => (&['-'], true),
        '-' => (&['+'], false),
        'P' if data => (&['N', 'M'], true),
        'P' => (&['N'], true),
        'N' => (&['P'], false),
        'M' if data => (&['P'], false),
        _ => return vec![],
    };
    // All of them take one byte.
    let other = |other| (format!("{}{other}{}{end}", &name[..at], &name[at + 1..]), positive);
    others.iter().map(other).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_go_by_their_names_as_in_kicad() {
        for (name, other) in [
            ("USB_D+", Some(("USB_D-", true))),
            ("USB_D-", Some(("USB_D+", false))),
            ("USB_DM", Some(("USB_DP", false))),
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
            assert_eq!(other_names(name).into_iter().next(), other, "{name}");
        }
    }

    #[test]
    fn pairs_of_usb_parts_are_found_by_their_pins() {
        // From the Jetson AGX Thor baseboard that comes with KiCad.
        let names = |name| {
            other_names(name)
                .into_iter()
                .map(|(other, _)| other)
                .collect::<Vec<_>>()
        };
        assert_eq!(names("Net-(U21-USB3DN_RXDM3)"), ["Net-(U21-USB3DN_RXDP3)"]);
        assert_eq!(
            names("Net-(U21-USB3DN_RXDP3)"),
            ["Net-(U21-USB3DN_RXDN3)", "Net-(U21-USB3DN_RXDM3)"]
        );
        assert!(names("Net-(R5-Pad1)").is_empty() && names("ROM").is_empty());
    }
}
