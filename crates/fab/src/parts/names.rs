//! The names that projects give to the same property. One writes `MPN`, another `Mfr. Part #`.

use std::collections::BTreeMap;

use ecad_model::Board;

use super::column::{Column, filled};

/// What a property is for, where the name tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Meaning {
    /// The part number of the maker.
    PartNumber,
    Maker,
    Lcsc,
    DigiKey,
    Mouser,
    Farnell,
    Arrow,
    /// A supplier's number, without saying which supplier.
    SupplierNumber,
}

impl Meaning {
    /// Those that say what to order, the maker's own number first.
    pub(super) const NUMBERS: [Self; 7] = [
        Self::PartNumber,
        Self::Lcsc,
        Self::DigiKey,
        Self::Mouser,
        Self::Farnell,
        Self::Arrow,
        Self::SupplierNumber,
    ];

    /// The usual names, written as [`plain`] gives them, the clearest first.
    fn names(self) -> &'static [&'static str] {
        match self {
            Self::PartNumber => &[
                "mpn",
                "manufacturerpartnumber",
                "manufacturerpartno",
                "manufacturerpart",
                "manufacturerpn",
                "manufacturernumber",
                "mfrpartnumber",
                "mfrpartno",
                "mfrpart",
                "mfrpn",
                "mfrno",
                "mfgpartnumber",
                "mfgpartno",
                "mfgpart",
                "mfgpn",
                "manpartno",
                "manufacturer1partnumber",
                "mp",
                "partnumber",
                "partno",
                "pn",
            ],
            Self::Maker => &[
                "manufacturer",
                "manufacturername",
                "mfr",
                "mfrname",
                "mfg",
                "mfgname",
                "mf",
                "manufacturer1",
                "maker",
            ],
            Self::Lcsc => &[
                "lcsc",
                "lcscpart",
                "lcscpartnumber",
                "lcscpartno",
                "lcscpn",
                "jlcpcb",
                "jlcpcbpart",
                "jlcpcbpartnumber",
                "jlc",
                "jlcpart",
                "jlcpn",
            ],
            Self::DigiKey => &[
                "digikey",
                "digikeypartnumber",
                "digikeypartno",
                "digikeypart",
                "digikeypn",
            ],
            Self::Mouser => &["mouser", "mouserpartnumber", "mouserpartno", "mouserpart", "mouserpn"],
            Self::Farnell => &[
                "farnell",
                "farnellpartnumber",
                "farnellpartno",
                "farnellpn",
                "farnellordercode",
            ],
            Self::Arrow => &["arrow", "arrowpartnumber", "arrowpartno", "arrowpn"],
            Self::SupplierNumber => &[
                "supplierpartnumber",
                "supplierpartno",
                "supplierpart",
                "supplierpn",
                "spn",
                "supplier1partnumber",
                "distributorpartnumber",
                "vendorpartnumber",
                "ordercode",
                "sku",
            ],
        }
    }

    /// The meaning of a name, and how clear the name is: 0 is the clearest.
    fn of(name: &str) -> Option<(Self, usize)> {
        let name = plain(name);
        let all = Self::NUMBERS.into_iter().chain([Self::Maker]);
        all.into_iter()
            .find_map(|meaning| Some((meaning, meaning.names().iter().position(|n| *n == name)?)))
    }
}

/// A name without case, spaces and signs, which people write as they like.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Properties of a design that say the same thing and make one column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SameProperty {
    /// The names as the design writes them, the clearest first.
    pub names: Vec<String>,
    /// The name that most parts have.
    pub title: String,
    pub meaning: Option<Meaning>,
}

/// The properties of a design's parts, each kind once.
pub(super) struct Names(pub Vec<SameProperty>);

impl Names {
    pub(super) fn of(board: &Board) -> Self {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for property in board.footprints.iter().flat_map(|part| &part.properties) {
            if !property.value.is_empty() && is_for_people(&property.name) {
                *counts.entry(&property.name).or_default() += 1;
            }
        }
        let mut names: Vec<(&str, usize)> = counts.into_iter().collect();
        // The clearest name leads, and of names that are as clear the one that is used most.
        names.sort_by_key(|(name, count)| (Meaning::of(name).map_or(0, |m| m.1), usize::MAX - count));
        let mut all: Vec<(SameProperty, usize)> = vec![];
        for (name, count) in names {
            let meaning = Meaning::of(name).map(|m| m.0);
            let same = |own: &SameProperty| match meaning {
                Some(_) => own.meaning == meaning,
                None => plain(&own.names[0]) == plain(name) && !plain(name).is_empty(),
            };
            match all
                .iter_mut()
                .find(|(own, _)| same(own) && agree(board, &own.names, name))
            {
                Some((own, most)) => {
                    own.names.push(name.to_owned());
                    if count > *most {
                        (own.title, *most) = (name.to_owned(), count);
                    }
                }
                None => {
                    let (names, title) = (vec![name.to_owned()], name.to_owned());
                    all.push((SameProperty { names, title, meaning }, count));
                }
            }
        }
        let mut all: Vec<SameProperty> = all.into_iter().map(|(own, _)| own).collect();
        // What parts are ordered by comes before the rest, of which some projects have a great many.
        all.sort_by_cached_key(|own| (own.meaning.is_none(), own.title.to_lowercase()));
        Self(all)
    }

    /// The property that a column asks for: the one of that name, or else one that means the same.
    pub(super) fn find(&self, asked: &str) -> Option<&SameProperty> {
        let by_name = self.0.iter().find(|own| own.names.iter().any(|name| name == asked));
        by_name.or_else(|| match Meaning::of(asked) {
            Some((meaning, _)) => {
                let same = self.0.iter().filter(|own| own.meaning == Some(meaning));
                same.min_by_key(|own| Meaning::of(&own.names[0]).map(|m| m.1))
            }
            None => self.0.iter().find(|own| plain(&own.names[0]) == plain(asked)),
        })
    }

    /// The names of everything with this meaning, the clearest first.
    pub(super) fn meaning(&self, meaning: Meaning) -> Vec<String> {
        let mut names: Vec<&String> = self
            .0
            .iter()
            .filter(|own| own.meaning == Some(meaning))
            .flat_map(|own| &own.names)
            .collect();
        names.sort_by_key(|name| Meaning::of(name).map(|m| m.1));
        names.into_iter().cloned().collect()
    }
}

/// Whether no part says one thing under these names and another under this one. Only then are they one column, or
/// something would be hidden.
fn agree(board: &Board, names: &[String], name: &str) -> bool {
    board.footprints.iter().all(|part| {
        let Some(text) = part.property(name).filter(|text| !text.is_empty()) else {
            return true;
        };
        let mut others = names.iter().filter_map(|name| part.property(name));
        let is_same = |other: &str| other == text || filled(other, part, board) == filled(text, part, board);
        others.all(|other| other.is_empty() || is_same(other))
    })
}

/// Whether a property is a column of its own, not one that is always there or a note of KiCad for itself.
fn is_for_people(name: &str) -> bool {
    const OTHERS: [&str; 6] = [
        "Reference",
        "Value",
        "Footprint",
        "Description",
        "Sheetname",
        "Sheetfile",
    ];
    !OTHERS.contains(&name) && !name.starts_with("ki_")
}

/// The columns that the parts list of a board can have: those that are always there, and the properties that some
/// part has, such as the maker's number.
pub fn columns_of(board: &Board) -> Vec<Column> {
    let own = Names::of(board).0.into_iter().map(|own| Column::Property(own.title));
    Column::FIXED.into_iter().chain(own).collect()
}
