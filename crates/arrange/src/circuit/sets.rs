//! From sets of pins to the nets of the circuit.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net as OldNet, Nets, Page, pins};

use super::asking::Asking;
use super::names::{Given, Namesake, Taken, given, has_name, others};
use super::{Circuit, Island, Net, NetKind, Origin, Piece, PinKey, Who};
use crate::Error;
use crate::drawing::unfit;
use crate::symbols::Flag;

impl Asking<'_> {
    /// Sorts what belongs together into nets.
    pub fn circuit(&self, page: &Page, now: &Nets) -> Result<Circuit, Error> {
        let mut pieces = self.pieces.clone();
        let mut sets: BTreeMap<usize, Set> = BTreeMap::new();
        for (n, piece) in pieces.iter().enumerate() {
            let defs = piece.pin_defs();
            for (k, def) in defs.iter().enumerate() {
                if self.hidden_name(piece, def).is_some() {
                    continue;
                }
                if let Some(root) = self.joins.pin(&self.key(page, piece, k)) {
                    let set = sets.entry(root).or_default();
                    set.pins.push((n, k));
                    set.namesakes.push(namesake(piece, def));
                }
            }
        }
        self.add_islands(page, now, &mut sets);
        self.add_hidden_names(&mut sets);
        for net in self.old.nets.all() {
            if let Some(set) = sets.get_mut(&self.joins.net(net)) {
                set.old.push(net);
            }
        }
        let mut taken = self.taken_names();
        let mut nets = Vec::new();
        for (&root, set) in &sets {
            let net = self.net(root, set, &mut taken, now, page)?;
            let places: HashSet<Point> = set.pins.iter().map(|&(n, k)| pieces[n].pin_defs()[k].at).collect();
            let is_alone = net.islands.is_empty() && !net.is_named && places.len() < 2 && one_piece(set);
            let is_done =
                set.pins.is_empty() && net.islands.len() < 2 && net.islands.iter().all(|i| i.has_name || !net.is_named);
            if is_alone || is_done {
                continue;
            }
            for &(n, k) in &set.pins {
                pieces[n].pins[k].net = Some(nets.len());
            }
            nets.push(net);
        }
        self.mark_unused(page, &mut pieces)?;
        Ok(Circuit::new(pieces, nets))
    }

    fn key(&self, page: &Page, piece: &Piece, pin: usize) -> PinKey {
        PinKey {
            instance: page.instance as u32,
            who: match piece.origin {
                Origin::New(part) => Who::New(part, piece.unit),
                Origin::Again(n) => Who::Old(page.sheet().symbols[n].uuid.clone()),
            },
            pin: pin as u32,
        }
    }

    /// The name that a hidden pin of a supply joins by itself. Nothing has to be drawn for one that stays on that net.
    fn hidden_name(&self, piece: &Piece, pin: &PinDef) -> Option<Arc<str>> {
        let is_hidden = self.keeps && pin.kind == PinKind::PowerIn && !pin.visible && !piece.def.power;
        let name = is_hidden.then(|| ecad_text::unescape(&pin.name))?;
        self.old.nets.named(&ecad_nets::escape(&name)).map(|_| name.into())
    }

    /// Notes which nets have such a name.
    fn add_hidden_names(&self, sets: &mut BTreeMap<usize, Set>) {
        for piece in &self.pieces {
            for name in piece.pin_defs().iter().filter_map(|pin| self.hidden_name(piece, pin)) {
                let net = self.old.nets.named(&ecad_nets::escape(&name));
                if let Some(set) = net.and_then(|net| sets.get_mut(&self.joins.net(net))) {
                    set.hidden = Some(name);
                }
            }
        }
    }

    /// Finds the set of everything that is left on the sheet.
    fn add_islands(&self, page: &Page, now: &Nets, sets: &mut BTreeMap<usize, Set>) {
        let sheet = page.sheet();
        let again: HashSet<usize> = self
            .pieces
            .iter()
            .filter_map(|p| match p.origin {
                Origin::Again(n) => Some(n),
                Origin::New(_) => None,
            })
            .collect();
        for (n, group) in now.groups().iter().enumerate() {
            if group.instance as usize != page.instance || group.bus {
                continue;
            }
            let on_pin = |item: &Item| match *item {
                Item::Pin(s, k) if !again.contains(&(s as usize)) => self.joins.pin(&PinKey {
                    instance: page.instance as u32,
                    who: Who::Old(sheet.symbols[s as usize].uuid.clone()),
                    pin: k,
                }),
                Item::SheetPin(..) => self.old.nets.net(page.instance, *item).map(|net| self.joins.net(net)),
                _ => None,
            };
            let is_again = |item: &Item| matches!(item, Item::Pin(s, _) if again.contains(&(*s as usize)));
            let by_name = || self.old.nets.named(now.name(group.net)).map(|net| self.joins.net(net));
            if group.items.iter().all(is_again) {
                continue;
            }
            let Some(root) = group.items.iter().find_map(on_pin).or_else(by_name) else {
                continue;
            };
            let set = sets.entry(root).or_default();
            set.islands.entry(group.net).or_default().push(n);
            let pins = group.items.iter().filter_map(|item| match *item {
                Item::Pin(s, k) => {
                    let symbol = &sheet.symbols[s as usize];
                    let all: Vec<&PinDef> = pins(sheet, symbol, page.unit(symbol)).collect();
                    let pin = all.get(k as usize)?;
                    Some(Namesake {
                        pins: all.len(),
                        reference: page.reference(symbol).into(),
                        name: pin.name.clone(),
                        number: pin.number.clone(),
                    })
                }
                _ => None,
            });
            set.namesakes.extend(pins);
        }
    }

    /// The names there are, so that a new one doesn't join what it should not.
    fn taken_names(&self) -> Taken {
        let mut taken = Taken::default();
        let sheet = self.old.page.sheet();
        sheet
            .labels
            .iter()
            .for_each(|l| taken.add(&ecad_text::unescape(&l.text)));
        for net in self.old.nets.all() {
            let name = self.old.nets.name(net);
            taken.add(&ecad_text::unescape(name.rsplit('/').next().unwrap_or(name)));
        }
        self.request
            .nets
            .iter()
            .filter_map(|j| j.name.as_ref())
            .for_each(|n| taken.add(n));
        taken
    }

    fn net(&self, root: usize, set: &Set, taken: &mut Taken, now: &Nets, page: &Page) -> Result<Net, Error> {
        let mut names: Vec<Given> = Vec::new();
        for &net in &set.old {
            names.extend(given(self.old.page, self.old.nets, net));
        }
        let fresh = self.joins.new_names(root);
        self.check_names(set, &fresh)?;
        let is_sign = |&(n, _): &(usize, usize)| self.pieces[n].is_sign();
        if let (Some(name), true, true) = (fresh.first(), set.old.is_empty(), set.pins.iter().all(is_sign)) {
            return unfit(format!(
                "There's no net {name} on the sheet. Say which pin the flag belongs to."
            ));
        }
        let best = names.iter().find(|n| n.flag.is_some()).cloned();
        let is_wired = self.keeps && best.is_none() && set.hidden.is_none();
        // It has a name on another sheet that holds here too, and has to be said here to join it.
        let elsewhere = self.old_names(set).find(|name| !name.starts_with('/'));
        let (name, flag, is_named) = match (best, fresh.first(), elsewhere) {
            (Some(Given { name, flag }), ..) => (name, flag, true),
            _ if is_wired => (taken.make_up(&set.namesakes), None, false),
            _ if let Some(name) = &set.hidden => (name.clone(), None, true),
            (None, Some(name), _) => (name.clone(), None, true),
            (None, None, Some(name)) if set.islands.is_empty() => (ecad_text::unescape(name).into(), None, true),
            _ => (taken.make_up(&set.namesakes), None, false),
        };
        let kind = if is_wired {
            NetKind::Signal
        } else {
            self.supplies.kind(&name)
        };
        let flag = flag.unwrap_or_else(|| match kind {
            NetKind::Signal if elsewhere.is_some() => Flag::Label(LabelKind::Global(PortShape::Passive)),
            NetKind::Signal => Flag::Label(LabelKind::Local),
            kind => self.supplies.flag(&name, kind),
        });
        let islands = set.islands.iter().map(|(&net, groups)| Island {
            has_name: given(page, now, net).iter().any(|g| g.name == name && g.flag.is_some()),
            groups: groups.clone(),
        });
        let left: Vec<Given> = set.islands.keys().flat_map(|&net| given(page, now, net)).collect();
        let is_left = |one: &(Arc<str>, Flag)| {
            let mut left = left.iter().filter(|left| left.name == one.0);
            left.any(|left| left.flag.as_ref().is_some_and(|flag| flag.reach() == one.1.reach()))
        };
        let mut others = if self.keeps {
            others(names, (&name, &flag))
        } else {
            Vec::new()
        };
        others.retain(|one| !is_left(one));
        Ok(Net {
            is_wired,
            others,
            islands: islands.collect(),
            name,
            kind,
            flag,
            is_named,
            // A name that the sheet or the project has already is somebody's own choice.
            is_telling: set
                .old
                .iter()
                .any(|&net| has_name(self.old.page.schematic, self.old.nets, net)),
        })
    }

    /// What the nets of a set were called, but for those that nothing but a pin gave a name.
    fn old_names<'s>(&'s self, set: &'s Set) -> impl Iterator<Item = &'s str> {
        let named = |net: &&OldNet| has_name(self.old.page.schematic, self.old.nets, **net);
        set.old.iter().filter(named).map(|&net| self.old.nets.name(net))
    }

    /// Refuses to join two nets that each have a name of their own.
    fn check_names(&self, set: &Set, fresh: &[Arc<str>]) -> Result<(), Error> {
        let all: Vec<String> = self
            .old_names(set)
            .map(ecad_nets::net_short)
            .chain(fresh.iter().map(|n| n.to_string()))
            .collect();
        match &all[..] {
            [one, other, ..] => unfit(format!(
                "That would join {one} and {other}. Cut the pins from one of them first."
            )),
            _ => Ok(()),
        }
    }

    /// Marks the pins that the request names, and those of parts drawn again that had a mark.
    fn mark_unused(&self, page: &Page, pieces: &mut [Piece]) -> Result<(), Error> {
        let before = self.old.page.sheet();
        for piece in pieces {
            let defs: Vec<PinDef> = piece.pin_defs().into_iter().cloned().collect();
            let was = match piece.origin {
                Origin::Again(n) => {
                    let uuid = &page.sheet().symbols[n].uuid;
                    before.symbols.iter().find(|s| s.uuid == *uuid)
                }
                Origin::New(_) => None,
            };
            let name = match piece.origin {
                Origin::New(part) => self.request.parts[part].reference.clone(),
                Origin::Again(_) => piece.reference.clone(),
            };
            for (pin, def) in std::iter::zip(&mut piece.pins, defs) {
                let asked = self
                    .request
                    .unused
                    .iter()
                    .any(|p| p.part == name && p.number == pin.number);
                if asked && pin.net.is_some() {
                    return unfit(format!(
                        "{name}.{} is joined, so it can't be marked as not connected.",
                        pin.number
                    ));
                }
                let had = was.is_some_and(|s| before.no_connects.contains(&s.apply(def.at)));
                pin.unused = pin.net.is_none() && (had || asked && def.kind != PinKind::NoConnect);
            }
        }
        Ok(())
    }
}

/// What belongs together, while it is being gathered.
#[derive(Default)]
struct Set {
    /// Pieces and their pins.
    pins: Vec<(usize, usize)>,
    namesakes: Vec<Namesake>,
    /// The groups on the sheet, by the nets they are now.
    islands: BTreeMap<OldNet, Vec<usize>>,
    /// The nets it was.
    old: Vec<OldNet>,
    /// The name that a hidden pin of a supply gives it.
    hidden: Option<Arc<str>>,
}

fn one_piece(set: &Set) -> bool {
    set.pins.iter().all(|(n, _)| *n == set.pins[0].0)
}

fn namesake(piece: &Piece, pin: &PinDef) -> Namesake {
    Namesake {
        pins: piece.pins.len(),
        reference: piece.reference.clone(),
        name: pin.name.clone(),
        number: pin.number.clone(),
    }
}
