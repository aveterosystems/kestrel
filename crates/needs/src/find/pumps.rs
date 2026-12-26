//! Flying capacitors: those that a charge pump moves its charge with, between two pins of one chip.

use super::{Finder, Near};
use crate::circuit::{Pin, Sort};
use crate::{Kind, Sure};

impl Finder<'_> {
    pub(super) fn pumps(&mut self) {
        let free: Vec<usize> = self.circuit.all(Sort::Capacitor).filter(|&c| self.is_free(c)).collect();
        for part in free {
            let Some([a, b]) = self.circuit.ends(part) else {
                continue;
            };
            let pair = self.circuit.of_sort(a, Sort::Chip).find(|&at| {
                let other = self.circuit.pin_on(at.0, b);
                other.is_some_and(|other| are_flying(self.circuit.pin(at), self.circuit.pin(other)))
            });
            let Some(to) = pair else { continue };
            self.near(Near {
                kind: Kind::Flying,
                part,
                to,
                limit: None,
                weight: 0.7,
                why: format!("carries the charge of the charge pump in {}", self.circuit.name(to.0)),
                sure: Sure::Certain,
                rule: None,
            });
        }
    }
}

/// `C1+` and `C1-`, `CAP+` and `CAP-`, or `CFLYP` and `CFLYN`. The pins of a sense amplifier, such as `CSP` and
/// `CSN`, are named alike but hold no charge.
fn are_flying(one: &Pin, other: &Pin) -> bool {
    let (Some((a, up)), Some((b, down))) = (one.signed(), other.signed()) else {
        return false;
    };
    let bare = a.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    a == b && up != down && matches!(bare, "C" | "CAP" | "CFLY" | "FLY" | "CF")
}
