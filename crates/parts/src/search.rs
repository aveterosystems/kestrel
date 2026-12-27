//! The parts that some words find, best first.

use std::{cmp::Reverse, sync::Arc};

use crate::{Index, Kind, SymbolPlace, kind_of};

/// All symbols of an index, made ready for searching.
#[derive(Default)]
pub struct Search {
    pub index: Arc<Index>,
    lines: Vec<Line>,
}

/// A symbol in small letters.
struct Line {
    place: SymbolPlace,
    kind: Kind,
    /// The name, then a line break and all else that is searched.
    text: Box<str>,
    name: usize,
    /// Whether it is one of the plain parts, such as `Device:R`, which come before all special ones.
    is_plain: bool,
}

/// What a search gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub places: Vec<SymbolPlace>,
    /// How many there are of each kind, in the order of [`Kind::ALL`], whichever kind was asked for.
    pub counts: [usize; Kind::ALL.len()],
}

impl Search {
    pub fn new(index: Arc<Index>) -> Self {
        let mut lines = Vec::new();
        for (n, library) in index.symbols.iter().enumerate() {
            for (m, symbol) in library.symbols.iter().enumerate() {
                let rest = [&*library.name, &symbol.description, &symbol.keywords, &symbol.footprint];
                let text = format!("{}\n{}", symbol.name, rest.join(" ")).to_lowercase();
                lines.push(Line {
                    place: SymbolPlace(n, m),
                    kind: kind_of(library, symbol),
                    name: text.find('\n').unwrap_or(text.len()),
                    text: text.into(),
                    is_plain: &*library.name == "Device",
                });
            }
        }
        Self { index, lines }
    }

    /// The parts that have every one of the words somewhere, of one kind if one is given. Those `among` which to look
    /// can be given too, and keep their order as long as there are no words.
    pub fn find(&self, words: &str, kind: Option<Kind>, among: Option<&[SymbolPlace]>) -> Found {
        let whole = words.trim().to_lowercase();
        let words: Vec<_> = whole.split_whitespace().collect();
        let mut found = Found::default();
        let mut ranked = Vec::new();
        let mut look = |n: usize, line: &Line| {
            if words.iter().all(|word| line.text.contains(word)) {
                found.counts[line.kind as usize] += 1;
                if kind.is_none_or(|kind| kind == line.kind) {
                    let is_as_given = whole.is_empty() && among.is_some();
                    let rank = (!is_as_given).then(|| line.rank(&whole, &words));
                    ranked.push((rank, n, line.place));
                }
            }
        };
        match among {
            Some(among) => {
                let lines = among.iter().filter_map(|place| self.line(*place));
                lines.enumerate().for_each(|(n, line)| look(n, line));
            }
            None => self.lines.iter().enumerate().for_each(|(n, line)| look(n, line)),
        }
        ranked.sort_unstable();
        found.places = ranked.into_iter().map(|(_, _, place)| place).collect();
        found
    }

    /// The parts that have the most of the words, best first, for when none has all of them. With each goes how many it
    /// has.
    pub fn nearest(&self, words: &str) -> Vec<(SymbolPlace, usize)> {
        let whole = words.trim().to_lowercase();
        let words: Vec<_> = whole.split_whitespace().collect();
        let mut ranked = Vec::new();
        for (n, line) in self.lines.iter().enumerate() {
            let has: Vec<&str> = words.iter().copied().filter(|word| line.text.contains(word)).collect();
            if !has.is_empty() {
                ranked.push((Reverse(has.len()), line.rank(&whole, &has), n, line.place));
            }
        }
        ranked.sort_unstable();
        let most = ranked.first().map(|first| first.0);
        let nearest = ranked.into_iter().take_while(|found| Some(found.0) == most);
        nearest.map(|(has, _, _, place)| (place, has.0)).collect()
    }

    fn line(&self, place: SymbolPlace) -> Option<&Line> {
        let at = self.lines.binary_search_by_key(&place, |line| line.place).ok()?;
        self.lines.get(at)
    }
}

impl Line {
    /// The less, the better: how well the name fits, then plain parts and short names first.
    fn rank(&self, whole: &str, words: &[&str]) -> (u8, bool, bool, usize) {
        if whole.is_empty() {
            // Short names first among the plain ones: C, D, L and R are what most people look for.
            let length = if self.is_plain { self.name } else { 0 };
            return (0, self.kind == Kind::PowerSymbols, !self.is_plain, length);
        }
        let (name, rest) = self.text.split_at(self.name);
        let fit = if name == whole {
            0
        } else if name.starts_with(whole) {
            1
        } else if name.contains(whole) || words.contains(&name) {
            2
        } else if words.iter().all(|word| name.contains(word)) {
            3
        } else if self.is_plain && rest.contains(whole) {
            4
        } else {
            5
        };
        (fit, self.kind == Kind::PowerSymbols, !self.is_plain, name.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SymbolEntry, SymbolLibrary};

    fn searched() -> Search {
        let library = |name: &str, symbols: &[(&str, &str, &str)]| SymbolLibrary {
            name: name.into(),
            path: "".into(),
            symbols: Arc::new(symbols.iter().map(entry).collect()),
            made: vec![],
        };
        let entry_list = [
            library(
                "Amplifier_Operational",
                &[("OPA333xxD", "Resistor trimmed amplifier", "U"), ("LM358-N", "", "U")],
            ),
            library(
                "Amplifier_Other",
                &[("LM358", "Two amplifiers", "U"), ("XLM358", "", "U")],
            ),
            library(
                "Device",
                &[
                    ("R", "Resistor", "R"),
                    ("R_Small", "Resistor, small", "R"),
                    ("C", "Capacitor", "C"),
                ],
            ),
            library("power", &[("GND", "Ground", "#PWR")]),
        ];
        Search::new(Arc::new(Index {
            symbols: entry_list.into(),
            ..Default::default()
        }))
    }

    fn entry((name, description, reference): &(&str, &str, &str)) -> SymbolEntry {
        SymbolEntry {
            name: (*name).into(),
            description: (*description).into(),
            reference: (*reference).into(),
            is_power: reference.starts_with('#'),
            ..Default::default()
        }
    }

    fn names(search: &Search, found: &Found) -> String {
        let names = found
            .places
            .iter()
            .map(|place| &*search.index.symbol(*place).unwrap().1.name);
        names.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn exact_names_come_first_and_every_word_must_be_there() {
        let search = searched();
        let find = |words| names(&search, &search.find(words, None, None));
        assert_eq!(find("lm358"), "LM358 LM358-N XLM358");
        assert_eq!(find("  Resistor "), "R R_Small OPA333xxD");
        assert_eq!(find("resistor small"), "R_Small");
        assert_eq!(find("amplifier two"), "LM358");
        assert_eq!(find("nothing like it"), "");
        let nearest = search.nearest("small capacitor resistor");
        assert_eq!(nearest.len(), 1);
        assert_eq!(nearest[0].1, 2);
        assert_eq!(&*search.index.symbol(nearest[0].0).unwrap().1.name, "R_Small");
        assert_eq!(search.nearest("nought"), []);
        // Without words the plain parts are at hand, and what names a supply is out of the way.
        assert!(find("").starts_with("R C R_Small ") && find("").ends_with(" GND"));
    }

    #[test]
    fn kinds_are_counted_whichever_is_shown() {
        let search = searched();
        let found = search.find("r", Some(Kind::Capacitors), None);
        assert_eq!(names(&search, &found), "C");
        let count = |kind| found.counts[kind as usize];
        assert_eq!(
            (
                count(Kind::Resistors),
                count(Kind::Capacitors),
                count(Kind::PowerSymbols)
            ),
            (2, 1, 1)
        );
        assert!(Kind::ALL.iter().enumerate().all(|(n, kind)| *kind as usize == n));
    }

    #[test]
    fn a_given_choice_keeps_its_order_until_words_rank_it() {
        let search = searched();
        let among = [
            SymbolPlace(2, 2),
            SymbolPlace(1, 0),
            SymbolPlace(2, 0),
            SymbolPlace(9, 9),
        ];
        assert_eq!(names(&search, &search.find("", None, Some(&among))), "C LM358 R");
        assert_eq!(names(&search, &search.find("r", None, Some(&among))), "R C LM358");
    }
}
