//! What goes from sheet to sheet, and which way.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page, pins, unescape};

use crate::Error;
use crate::drawing::unfit;

/// A sheet that stands on the first one as a box.
#[derive(Clone, Debug)]
pub(super) struct SheetBox {
    /// Its place in the list of the first sheet.
    pub child: usize,
    pub sheet: usize,
    /// Its use, a place in [`Schematic::instances`].
    pub instance: usize,
}

/// Where a signal enters or leaves a sheet.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct End {
    /// A place in [`Signals::boxes`].
    pub on: usize,
    /// What the label on the sheet says, and the pin of its box.
    pub name: Arc<str>,
    pub shape: PortShape,
}

/// A net that goes on on other sheets.
#[derive(Clone, Debug)]
pub(super) struct Signal {
    pub name: Arc<str>,
    pub ends: Vec<End>,
    /// It was two nets or more, one with global labels and others with pins of boxes.
    pub was_apart: bool,
}

/// All that a block diagram shows.
#[derive(Clone, Debug, Default)]
pub(super) struct Signals {
    pub boxes: Vec<SheetBox>,
    pub all: Vec<Signal>,
}

/// What labels are known by before they are joined: a name that holds everywhere, or a net of the first sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Root<'a> {
    Name(&'a str),
    Net(Net),
}

/// The parts that stand on the first sheet, by their references.
pub fn first_sheet_parts(schematic: &Schematic) -> Vec<Arc<str>> {
    let Some(page) = Page::new(schematic, 0) else {
        return Vec::new();
    };
    let symbols = page.sheet().symbols.iter();
    let names: BTreeSet<&str> = symbols.map(|symbol| page.reference(symbol)).collect();
    names.into_iter().map(Into::into).collect()
}

/// Finds the boxes of the first sheet, and what goes between them.
pub(super) fn read(schematic: &Schematic) -> Result<Signals, Error> {
    let boxes = boxes(schematic);
    if boxes.is_empty() {
        return unfit("There are no sheets on the first one yet. Draw the circuits on sheets of their own first.");
    }
    let nets = Nets::build(schematic);
    let kept = kept_names(schematic, &nets);
    let mut ends: BTreeMap<Root, Vec<End>> = BTreeMap::new();
    let texts: Vec<Vec<(String, bool)>> = boxes.iter().map(|one| labels(schematic, one.sheet)).collect();
    for (on, one) in boxes.iter().enumerate() {
        for (text, is_global) in texts[on].iter().filter(|(text, _)| !kept.contains(text)) {
            let pin = (!is_global).then(|| pin(schematic, one, text)).flatten();
            let net = pin.and_then(|pin| nets.net(0, pin));
            let end = End {
                on,
                name: text.as_str().into(),
                shape: PortShape::Passive,
            };
            let ends = ends.entry(net.map_or(Root::Name(text), Root::Net)).or_default();
            if !ends.contains(&end) {
                ends.push(end);
            }
        }
    }
    let mut all = joined(ends);
    name_apart(&mut all);
    for signal in &mut all {
        give_ways(schematic, &nets, &boxes, signal);
    }
    Ok(Signals { boxes, all })
}

fn boxes(schematic: &Schematic) -> Vec<SheetBox> {
    let Some(page) = Page::new(schematic, 0) else {
        return Vec::new();
    };
    let children = page.sheet().children.iter().enumerate();
    let found = children.filter_map(|(child, one)| {
        let path = format!("{}/{}", schematic.instances[0].path, one.uuid);
        let instance = schematic.instances.iter().position(|place| *place.path == *path)?;
        Some(SheetBox {
            child,
            sheet: schematic.instances[instance].sheet,
            instance,
        })
    });
    found.collect()
}

/// Names that stay global: those of supplies, and what sheets further down have.
fn kept_names(schematic: &Schematic, nets: &Nets) -> BTreeSet<String> {
    let mut kept = BTreeSet::new();
    for (instance, place) in schematic.instances.iter().enumerate() {
        let is_deep = place.parent.is_some_and(|above| above != 0);
        for (n, label) in schematic.sheets[place.sheet].labels.iter().enumerate() {
            let is_supply = || {
                let net = nets.net(instance, Item::Label(n as u32));
                net.is_some_and(|net| nets.items(net).iter().any(|on| is_supply_sign(schematic, *on)))
            };
            if matches!(label.kind, LabelKind::Global(_)) && (is_deep || is_supply()) {
                kept.insert(unescape(&label.text));
            }
        }
    }
    kept
}

fn is_supply_sign(schematic: &Schematic, (instance, item): (u32, Item)) -> bool {
    let Item::Pin(symbol, _) = item else { return false };
    let sheet = &schematic.sheets[schematic.instances[instance as usize].sheet];
    let def = sheet.symbols[symbol as usize].def;
    def.and_then(|def| sheet.library.get(def)).is_some_and(|def| def.power)
}

/// What the labels say that go on beyond a sheet, and whether each does so by a global name.
fn labels(schematic: &Schematic, sheet: usize) -> Vec<(String, bool)> {
    let labels = schematic.sheets[sheet].labels.iter();
    let on = labels.filter_map(|label| match label.kind {
        LabelKind::Global(_) => Some((unescape(&label.text), true)),
        LabelKind::Hierarchical(_) => Some((unescape(&label.text), false)),
        LabelKind::Local | LabelKind::Directive => None,
    });
    on.collect::<BTreeSet<_>>().into_iter().collect()
}

/// The pin that a box has for a label.
fn pin(schematic: &Schematic, one: &SheetBox, name: &str) -> Option<Item> {
    let child = &schematic.sheets[schematic.instances[0].sheet].children[one.child];
    let place = child.pins.iter().position(|pin| unescape(&pin.text) == name)?;
    Some(Item::SheetPin(one.child as u32, place as u32))
}

/// One signal for each net. A name joins the net whose pins have it, if there is just one.
fn joined(mut ends: BTreeMap<Root, Vec<End>>) -> Vec<Signal> {
    let names: Vec<&str> = ends
        .keys()
        .filter_map(|root| match root {
            Root::Name(name) => Some(*name),
            Root::Net(_) => None,
        })
        .collect();
    let mut were_apart = BTreeSet::new();
    for name in names {
        let is_it = |(root, ends): &(&Root, &Vec<End>)| {
            matches!(root, Root::Net(_)) && ends.iter().any(|end| *end.name == *name)
        };
        let mut same = ends.iter().filter(is_it).map(|(root, _)| *root);
        if let (Some(net), None) = (same.next(), same.next()) {
            let more = ends.remove(&Root::Name(name)).unwrap_or_default();
            let all = ends.entry(net).or_default();
            for end in more {
                if !all.contains(&end) {
                    all.push(end);
                    were_apart.insert(net);
                }
            }
        }
    }
    let goes_on = |(root, ends): &(Root, Vec<End>)| matches!(root, Root::Net(_)) || ends.len() > 1;
    let signals = ends.into_iter().filter(goes_on).map(|(root, mut ends)| {
        ends.sort_by(|a, b| (a.on, &a.name).cmp(&(b.on, &b.name)));
        Signal {
            name: ends[0].name.clone(),
            ends,
            was_apart: were_apart.contains(&root),
        }
    });
    let mut signals: Vec<Signal> = signals.collect();
    signals.sort_by(|a, b| natural(&a.name).cmp(&natural(&b.name)));
    signals
}

/// Two nets may have pins of one name. On the diagram a name joins, so the later ones get a number.
fn name_apart(signals: &mut [Signal]) {
    let mut taken: BTreeSet<Arc<str>> = BTreeSet::new();
    for signal in signals {
        let mut number = 2;
        let first = signal.name.clone();
        while !taken.insert(signal.name.clone()) {
            signal.name = format!("{first}_{number}").into();
            number += 1;
        }
    }
}

/// D2 before D10.
fn natural(name: &str) -> Vec<(u64, &str)> {
    let mut parts = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        let letters = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        let digits = rest[letters..].find(|c: char| !c.is_ascii_digit());
        let end = digits.map_or(rest.len(), |digits| letters + digits);
        parts.push((0, &rest[..letters]));
        parts.push((rest[letters..end].parse().unwrap_or(u64::MAX), ""));
        rest = &rest[end..];
    }
    parts
}

/// What the pins of a net on one sheet do with it.
#[derive(Clone, Copy, Default)]
struct Doing {
    drives: bool,
    goes_both_ways: bool,
}

/// Says which way the signal goes at each of its ends, from what its pins do. One that somebody has said stays.
fn give_ways(schematic: &Schematic, nets: &Nets, boxes: &[SheetBox], signal: &mut Signal) {
    let all: Vec<Doing> = signal
        .ends
        .iter()
        .map(|end| doing(schematic, nets, &boxes[end.on], end))
        .collect();
    let drivers = all.iter().filter(|one| one.drives).count();
    let is_two_way = all.iter().any(|one| one.goes_both_ways);
    for (end, one) in signal.ends.iter_mut().zip(all) {
        let worked_out = match (drivers, one.drives) {
            (1, true) => PortShape::Output,
            (1, false) => PortShape::Input,
            (0, _) if !is_two_way => PortShape::Passive,
            _ => PortShape::Bidirectional,
        };
        end.shape = said(schematic, &boxes[end.on], end).unwrap_or(worked_out);
    }
}

fn doing(schematic: &Schematic, nets: &Nets, one: &SheetBox, end: &End) -> Doing {
    let sheet = &schematic.sheets[one.sheet];
    let mut labels = sheet.labels.iter();
    let label = labels.position(|label| goes_beyond(label) && unescape(&label.text) == *end.name);
    let net = label.and_then(|n| nets.net(one.instance, Item::Label(n as u32)));
    let mut doing = Doing::default();
    let below = &schematic.instances[one.instance].path;
    for &(instance, item) in net.map_or(&[][..], |net| nets.items(net)) {
        let Some(page) = Page::new(schematic, instance as usize) else {
            continue;
        };
        let is_here = schematic.instances[instance as usize].path.strip_prefix(&**below);
        let Item::Pin(symbol, pin) = item else { continue };
        if !is_here.is_some_and(|rest| rest.is_empty() || rest.starts_with('/')) {
            continue;
        }
        let symbol = &page.sheet().symbols[symbol as usize];
        let kind = pins(page.sheet(), symbol, page.unit(symbol)).nth(pin as usize);
        match kind.map(|pin| pin.kind) {
            Some(
                PinKind::Output | PinKind::TriState | PinKind::PowerOut | PinKind::OpenCollector | PinKind::OpenEmitter,
            ) => doing.drives = true,
            Some(PinKind::Bidirectional) => doing.goes_both_ways = true,
            _ => {}
        }
    }
    doing
}

pub(super) fn goes_beyond(label: &Label) -> bool {
    matches!(label.kind, LabelKind::Global(_) | LabelKind::Hierarchical(_))
}

/// The way that a hierarchical label has already.
fn said(schematic: &Schematic, one: &SheetBox, end: &End) -> Option<PortShape> {
    let mut labels = schematic.sheets[one.sheet].labels.iter();
    labels.find_map(|label| match label.kind {
        LabelKind::Hierarchical(shape) if shape != PortShape::Passive && unescape(&label.text) == *end.name => {
            Some(shape)
        }
        _ => None,
    })
}

impl Signals {
    /// Takes the cover out of the boxes, as it has no circuit. Returns its place in the list of the first sheet.
    pub fn take_cover(&mut self, schematic: &Schematic) -> Option<usize> {
        let is_cover = |one: &SheetBox| *schematic.instances[one.instance].name == *super::COVER;
        let place = self.boxes.iter().position(is_cover)?;
        let has_ends = self
            .all
            .iter()
            .flat_map(|signal| &signal.ends)
            .any(|end| end.on == place);
        if has_ends {
            return None;
        }
        let ends = self.all.iter_mut().flat_map(|signal| &mut signal.ends);
        ends.filter(|end| end.on > place).for_each(|end| end.on -= 1);
        Some(self.boxes.remove(place).child)
    }

    pub fn newly_joined(&self) -> Vec<Arc<str>> {
        let apart = self.all.iter().filter(|signal| signal.was_apart);
        apart.map(|signal| signal.name.clone()).collect()
    }
}
