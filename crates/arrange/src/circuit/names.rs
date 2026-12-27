//! What each net is called on the sheet, and by which kind of label or symbol.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page, pins, property};
use ecad_text::{plain, unescape};

use crate::symbols::{Flag, Reach};

/// A name that something on the sheet gives a net.
#[derive(Clone, Debug)]
pub(super) struct Given {
    pub name: Arc<str>,
    /// `None` for the pin of a child sheet, which nothing else can be named after.
    pub flag: Option<Flag>,
}

impl Given {
    /// Names that reach further go first, as they name the net.
    fn rank(&self) -> u8 {
        match self.flag {
            Some(Flag::Supply(_)) => 0,
            Some(Flag::Label(LabelKind::Global(_))) => 1,
            Some(Flag::Label(LabelKind::Hierarchical(_))) => 2,
            Some(Flag::Label(_)) => 3,
            None => 4,
        }
    }
}

/// The names a net has on one use of a sheet, that which reaches furthest first.
pub(super) fn given(page: &Page, nets: &Nets, net: Net) -> Vec<Given> {
    let groups = nets.groups_of(net).iter().map(|&g| &nets.groups()[g as usize]);
    let here = groups.filter(|g| g.instance as usize == page.instance);
    let mut all: Vec<Given> = here
        .flat_map(|g| &g.names)
        .filter_map(|(item, _)| name_of(page, *item))
        .collect();
    all.sort_by(|a, b| (a.rank(), &a.name).cmp(&(b.rank(), &b.name)));
    all
}

/// Names of a net apart from its first one, each as often as it says something of its own. A label that only holds on
/// the sheet says nothing beside another one of the same name, and neither does a second one that holds everywhere.
pub(super) fn others(all: Vec<Given>, first: (&str, &Flag)) -> Vec<(Arc<str>, Flag)> {
    let mut others: Vec<(Arc<str>, Flag)> = Vec::new();
    for Given { name, flag } in all {
        let Some(flag) = flag else { continue };
        let says = |other: &str, by: &Flag| *other == *name && [Reach::Sheet, by.reach()].contains(&flag.reach());
        let is_said = says(first.0, first.1) || others.iter().any(|(other, by)| says(other, by));
        if !is_said {
            others.push((name, flag));
        }
    }
    others
}

/// Whether anything but a pin names a net, on any sheet.
pub(super) fn has_name(schematic: &Schematic, nets: &Nets, net: Net) -> bool {
    nets.groups_of(net).iter().any(|&g| {
        let group = &nets.groups()[g as usize];
        let page = Page::new(schematic, group.instance as usize);
        page.is_some_and(|page| group.names.iter().any(|(item, _)| name_of(&page, *item).is_some()))
    })
}

fn name_of(page: &Page, item: Item) -> Option<Given> {
    let sheet = page.sheet();
    match item {
        Item::Label(n) => {
            let label = sheet.labels.get(n as usize)?;
            Some(Given {
                name: unescape(&label.text).into(),
                flag: Some(Flag::Label(label.kind)),
            })
        }
        Item::Pin(n, k) => {
            let symbol = sheet.symbols.get(n as usize)?;
            let def = sheet.library.get(symbol.def?)?;
            let pin = pins(sheet, symbol, page.unit(symbol)).nth(k as usize)?;
            // A flag that says that a net has a supply doesn't name it.
            (def.power && pin.kind == PinKind::PowerIn).then(|| Given {
                name: unescape(property(&symbol.properties, "Value").unwrap_or("")).into(),
                flag: Some(Flag::Supply(def.clone())),
            })
        }
        Item::SheetPin(n, k) => Some(Given {
            name: unescape(&sheet.children.get(n as usize)?.pins.get(k as usize)?.text).into(),
            flag: None,
        }),
        _ => None,
    }
}

/// A pin that a net without a name can be called after.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Namesake {
    /// Fewer pins make a duller name.
    pub pins: usize,
    pub reference: Arc<str>,
    pub name: Arc<str>,
    pub number: Arc<str>,
}

/// Names that are taken, so that no two nets get the same.
#[derive(Default)]
pub(super) struct Taken(HashSet<String>);

impl Taken {
    pub fn add(&mut self, name: &str) {
        self.0.insert(name.to_owned());
    }

    /// A name for a net, after the most telling of its pins: `U1_FB`.
    pub fn make_up(&mut self, pins: &[Namesake]) -> Arc<str> {
        let telling = |pin: &Namesake| pin.name.chars().any(char::is_alphabetic);
        let best = pins.iter().min_by_key(|pin| {
            let dull = std::cmp::Reverse((telling(pin), pin.pins));
            (dull, &pin.reference, &pin.number)
        });
        let first = best.map_or("N".to_owned(), |pin| {
            let own = plain(&unescape(&pin.name));
            let own = own.split(['/', ' ', '(']).next().unwrap_or("");
            let end = if telling(pin) && !own.is_empty() {
                own
            } else {
                &pin.number
            };
            format!("{}_{end}", pin.reference)
        });
        let mut name = first.clone();
        let mut n = 2;
        while !self.0.insert(name.clone()) {
            name = format!("{first}_{n}");
            n += 1;
        }
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nets_are_called_after_their_most_telling_pin() {
        let pin = |reference: &str, pins, name: &str, number: &str| Namesake {
            pins,
            reference: reference.into(),
            name: name.into(),
            number: number.into(),
        };
        let mut taken = Taken::default();
        let pins = [
            pin("R1", 2, "~", "1"),
            pin("U1", 8, "~{RESET}/PB5", "3"),
            pin("Q1", 3, "G", "1"),
        ];
        assert_eq!(&*taken.make_up(&pins), "U1_RESET");
        assert_eq!(&*taken.make_up(&pins), "U1_RESET_2");
        assert_eq!(&*taken.make_up(&pins[..1]), "R1_1");
    }
}
