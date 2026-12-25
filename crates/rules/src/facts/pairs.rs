//! Which nets belong together as a differential pair, which their names tell.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{Board, NetId};

/// What a net knows of the pair it is one half of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// What the names of both nets start with.
    pub name: Arc<str>,
    /// The other half.
    pub other: NetId,
    pub is_positive: bool,
}

/// The pair each net of the board is one half of, by net number.
pub fn all(board: &Board) -> Vec<Option<Pair>> {
    let by_name: HashMap<&str, usize> = board.nets.iter().enumerate().map(|(n, net)| (&*net.name, n)).collect();
    let pair = |name: &str| {
        let (base, other, is_positive) = split(name)?;
        let other = *by_name.get(other.as_str())?;
        Some(Pair {
            name: base.into(),
            other: NetId(other as u32),
            is_positive,
        })
    };
    board.nets.iter().map(|net| pair(&net.name)).collect()
}

/// What a name starts with, the name of the other half, and whether this is the positive one.
/// Ported from `DRC_ENGINE::MatchDpSuffix` in KiCad's `pcbnew/drc/drc_engine.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
fn split(name: &str) -> Option<(&str, String, bool)> {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    let after = &name[base.len()..];
    let sign = base.chars().next_back()?;
    let other = match sign {
        '+' => '-',
        '-' => '+',
        'P' => 'N',
        'N' => 'P',
        _ => return None,
    };
    let base = &base[..base.len() - 1];
    Some((base, format!("{base}{other}{after}"), matches!(sign, '+' | 'P')))
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn halves_of_pairs_find_each_other() {
        assert_eq!(split("USB_P"), Some(("USB_", "USB_N".to_owned(), true)));
        assert_eq!(split("CLK-"), Some(("CLK", "CLK+".to_owned(), false)));
        assert_eq!(split("DN_12"), Some(("D", "DP_12".to_owned(), false)));
        assert_eq!(split("GND1x"), None);
        assert_eq!(split("12"), None);
    }
}
