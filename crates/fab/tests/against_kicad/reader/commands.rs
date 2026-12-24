//! The commands between two `%`: the format, apertures, macros and attributes.

use super::areas;
use super::gerber::{Aperture, Reader};
use super::macros::{self, Macro};

impl Reader {
    pub(super) fn extended(&mut self, words: &str) {
        let Some(words) = words.strip_suffix('*') else {
            return self.fault(format!("no * at the end of {words}"));
        };
        let (code, rest) = words.split_at(words.len().min(2));
        match code {
            "FS" => self.format(rest),
            "MO" => self.unit = Some(if rest == "MM" { 1e6 } else { 25.4e6 }),
            "LP" => self.dark = rest == "D",
            "AM" => {
                let mut blocks = rest.split('*').map(str::to_owned);
                let name = blocks.next().unwrap_or_default();
                let plain = |c: char| c.is_ascii_alphanumeric() || "._$".contains(c);
                if name.is_empty()
                    || name.len() > 127
                    || !name.chars().all(plain)
                    || name.starts_with(|c: char| c.is_ascii_digit())
                {
                    self.fault(format!("macro name {name}"));
                }
                let blocks = blocks.collect();
                if self.macros.insert(name.clone(), Macro { blocks }).is_some() {
                    self.fault(format!("macro {name} is there twice"));
                }
            }
            "AD" => self.define(rest),
            "TF" => {
                let (name, fields) = attribute(rest);
                if self.out.objects > 0 {
                    self.fault(format!("{name} comes after the first object"));
                }
                self.out.attributes.insert(name, fields);
            }
            "TA" | "TO" => {
                let (name, fields) = attribute(rest);
                if name == ".P" {
                    let function = self.out.attributes.get(".FileFunction").cloned().unwrap_or_default();
                    if function.first().is_none_or(|f| f != "Copper") || function.last().is_some_and(|f| f == "Inr") {
                        self.fault(".P away from the outer copper");
                    }
                }
                self.held.insert(name, fields.join(","));
            }
            "TD" if rest.is_empty() => self.held.clear(),
            "TD" => {
                if self.held.remove(rest).is_none() {
                    self.fault(format!("{rest} is deleted but not there"));
                }
            }
            _ => self.fault(format!("unknown command {code}")),
        }
    }

    fn format(&mut self, rest: &str) {
        let digits = rest.strip_prefix("LAX").and_then(|r| r.split_once('Y'));
        match digits {
            Some((x, y)) if x == y && x.starts_with('4') && ["5", "6"].contains(&&x[1..]) => {
                let decimals: i32 = x[1..].parse().unwrap();
                self.step = Some(10f64.powi(-decimals));
            }
            _ => self.fault(format!("format {rest}")),
        }
    }

    fn define(&mut self, rest: &str) {
        let Some(unit) = self.unit else {
            return self.fault("an aperture before the unit");
        };
        let rest = rest.strip_prefix('D').unwrap_or(rest);
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let code: u32 = rest[..end].parse().unwrap_or(0);
        if code < 10 || self.apertures.contains_key(&code) {
            self.fault(format!("aperture number {code}"));
        }
        let (name, given) = rest[end..].split_once(',').unwrap_or((&rest[end..], ""));
        let given: Vec<f64> = given
            .split('X')
            .filter(|g| !g.is_empty())
            .map(|g| g.parse().unwrap_or(f64::NAN))
            .collect();
        let size = |i: usize| given.get(i).copied().unwrap_or(f64::NAN) * unit;
        if given.iter().any(|g| g.is_nan()) || (name != "C" && "RO".contains(name) && given.contains(&0.0)) {
            self.fault(format!("sizes of aperture {code}"));
        }
        let mut circle = None;
        let shape = match name {
            "C" => {
                circle = Some(size(0));
                vec![areas::disc((0.0, 0.0), size(0))]
            }
            "R" => {
                let (x, y) = (size(0) / 2.0, size(1) / 2.0);
                vec![areas::ring([(-x, -y), (x, -y), (x, y), (-x, y)])]
            }
            "O" => {
                let (x, y) = (size(0), size(1));
                let half = ((x - y).max(0.0) / 2.0, (y - x).max(0.0) / 2.0);
                vec![areas::capsule((-half.0, -half.1), half, x.min(y))]
            }
            _ => match self.macros.get(name) {
                Some(wanted) => macros::picture(wanted, &given, unit, &mut self.out.faults),
                None => return self.fault(format!("no macro {name}")),
            },
        };
        let function = self.held.get(".AperFunction").cloned().unwrap_or_default();
        self.apertures.insert(
            code,
            Aperture {
                shape,
                circle,
                function,
            },
        );
    }
}

fn attribute(text: &str) -> (String, Vec<String>) {
    let mut fields = text.split(',').map(str::to_owned);
    (fields.next().unwrap_or_default(), fields.collect())
}
