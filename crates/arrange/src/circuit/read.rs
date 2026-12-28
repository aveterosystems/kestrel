//! From the schematic and the request to the circuit.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page};

use super::asking::Asking;
use super::before::{Before, pins_of};
use super::kinds::Supplies;
use super::loosen::{Loose, loosen};
use super::on_sheet::beginnings;
use super::pieces::{number_parts, pieces_of};
use super::straps::to_their_chips;
use super::titles::Groups;
use super::wire_looks::WireLooks;
use super::{Circuit, Joins, Kept, Note, Piece};
use crate::panels::{Settling, found};
use crate::sections::Sections;
use crate::squares::Area;
use crate::{Error, Request};

/// The circuit, and what is known of the schematic it goes on.
pub(crate) struct Reading {
    pub instance: usize,
    pub circuit: Circuit,
    pub joins: Joins,
    pub loose: Loose,
    /// The nets of the schematic once everything is loose.
    pub nets: Nets,
    /// Where the nets begin that are there already: a symbol, and which of its pins.
    pub beginnings: HashMap<Net, (usize, usize)>,
    /// Where pins of parts that stay in their places get a no-connect mark.
    pub open_places: BTreeSet<Point>,
    /// What each new part is called.
    pub names: Vec<Arc<str>>,
    /// The groups that stay on the sheet under their titles, and what they cover.
    pub standing: BTreeMap<Arc<str>, Area>,
    /// The sections of the sheet, if parts have to stay in them.
    pub sections: Option<Sections>,
    /// Texts that go with parts, and titles that go with their groups, by their places on the sheet.
    pub notes: Vec<Note>,
    /// How the blocks of the sheet share it in the end, if they all have frames.
    pub settling: Option<Settling>,
    /// The blocks in frames that are drawn again as a whole, in new frames.
    pub old_panels: Vec<OldPanel>,
    pub carried: Vec<usize>,
    /// What has to be the same, if nothing may change but places, and whether what is drawn again goes back to where
    /// it was.
    pub kept: Option<Kept>,
    /// How its wires look, if it's kept.
    pub looks: Option<WireLooks>,
    pub goes_back: bool,
    /// Parts that are drawn again although nobody asked for it.
    pub moved: Vec<Arc<str>>,
}

/// The frame of a block that goes, with its note.
pub(crate) struct OldPanel {
    pub name: Arc<str>,
    pub frame: usize,
    /// Its place among the texts of the sheet, and what it says.
    pub note: Option<(usize, Arc<str>)>,
    /// Whether that text went with the title already.
    is_note_gone: bool,
}

impl OldPanel {
    /// What has to go yet.
    pub fn items(&self) -> impl Iterator<Item = Item> {
        let note = self.note.as_ref().filter(|_| !self.is_note_gone);
        let note = note.map(|note| Item::Text(note.0 as u32));
        [Item::Shape(self.frame as u32)].into_iter().chain(note)
    }
}

impl Reading {
    /// What the group of a piece covers, if that stays on the sheet.
    pub fn stands_at(&self, piece: &Piece) -> Option<Area> {
        let group = piece.group.as_ref().filter(|group| group.title.is_none())?;
        self.standing.get(&group.name).copied()
    }
}

/// Reads what a request means on a schematic. `only` are symbols that change their places and nothing else, for a request
/// that asks for nothing. With `settling` every block of the sheet has a frame, or gets one.
pub(crate) fn read(
    schematic: &Schematic,
    request: &Request,
    only: Option<&BTreeSet<usize>>,
    settling: Option<Settling>,
) -> Result<Reading, Error> {
    let instance = schematic
        .instances
        .iter()
        .position(|i| i.sheet == request.sheet as usize);
    let page = instance.and_then(|i| Page::new(schematic, i));
    let Some(page) = page else {
        return Err(Error::Unfit(format!("The schematic has no sheet {}.", request.sheet)));
    };
    let nets = Nets::build(schematic);
    let names = number_parts(schematic, &request.parts)?;
    let old = Before {
        page: &page,
        nets: &nets,
    };
    let chosen = only.map_or_else(|| old.chosen(&request.again), |only| Ok(only.clone()))?;
    let cut = old.cut(&request.cut)?;
    let joined = request.nets.iter().flat_map(|net| &net.pins);
    let joined: Vec<(usize, usize)> = joined.flat_map(|pin| pins_of(&page, pin)).collect();
    let mut all = chosen.clone();
    let found = found(&page);
    let sections = only.map(|only| {
        if settling.is_some() {
            Sections::open(&page, only)
        } else {
            Sections::of(&page, only)
        }
    });
    let (loose, groups, old_panels) = loop {
        let groups = Groups::of(&page, &nets, &all, sections.as_ref(), &found);
        let whole = found.panels.iter().filter(|panel| groups.titles.contains(&panel.title));
        let notes = whole.clone().filter_map(|panel| panel.note);
        let rewritten = groups.titles.iter().copied().chain(notes).filter(|_| only.is_none());
        let loose = loosen(&page, &nets, &all, &cut, &joined, &rewritten.collect::<Vec<_>>())?;
        if loose.stuck.is_empty() {
            let whole = whole.filter(|_| only.is_none() || settling.is_some());
            let old: Vec<OldPanel> = whole
                .map(|panel| OldPanel {
                    name: panel.name.clone(),
                    frame: panel.frame,
                    note: panel.note.map(|n| (n, page.sheet().texts[n].text.clone())),
                    is_note_gone: only.is_none(),
                })
                .collect();
            break (loose, groups, old);
        }
        all.extend(&loose.stuck);
    };
    let moved: BTreeSet<Arc<str>> = all
        .difference(&chosen)
        .map(|&n| page.reference(&page.sheet().symbols[n]).into())
        .collect();
    let now = Nets::build(&loose.schematic);
    let after = Page {
        schematic: &loose.schematic,
        ..page
    };
    let pieces = pieces_of(
        &request.parts,
        &names,
        &after,
        &loose.chosen,
        &groups.names,
        sections.as_ref(),
    );
    let mut asking = Asking {
        old,
        request,
        pieces,
        joins: Joins::of(schematic, &nets, &old.keys(&cut)),
        supplies: Supplies::of(&request.power, page.sheet()),
        keeps: only.is_some(),
    };
    asking.join_all()?;
    let mut circuit = asking.circuit(&after, &now)?;
    if settling.is_some() {
        to_their_chips(&mut circuit, only.is_some());
    }
    let open_places = asking.open_places(&after, &now)?;
    Ok(Reading {
        instance: page.instance,
        circuit,
        open_places,
        joins: asking.joins,
        beginnings: beginnings(&after, &now, &loose.chosen, &asking.supplies),
        nets: now,
        names,
        standing: groups.standing,
        sections,
        carried: if only.is_some() { groups.titles } else { Vec::new() },
        notes: groups.notes,
        kept: only.map(|_| Kept::of(&page, &nets)),
        looks: only.map(|_| WireLooks::of(&page, &nets)),
        goes_back: false,
        settling,
        old_panels,
        moved: moved.into_iter().collect(),
        loose,
    })
}

/// How many titles a sheet has, if every one of some parts stands under one of ours.
pub(crate) fn titled(page: &Page, parts: &BTreeSet<usize>) -> Option<usize> {
    let groups = Groups::of(page, &Nets::build(page.schematic), parts, None, &found(page));
    let is_titled = |n: &usize| groups.names.contains_key(&page.sheet().symbols[*n].uuid);
    (!parts.is_empty() && parts.iter().all(is_titled)).then_some(groups.titles.len())
}

/// The parts to draw again if whole blocks are: those of a request, and all that stand under one title with a part that
/// it joins.
pub(crate) fn whole_blocks(schematic: &Schematic, nets: &Nets, request: &Request) -> Vec<Arc<str>> {
    let instance = schematic
        .instances
        .iter()
        .position(|i| i.sheet == request.sheet as usize);
    let Some(page) = instance.and_then(|i| Page::new(schematic, i)) else {
        return request.again.clone();
    };
    let sheet = page.sheet();
    let is_free = |symbol: &Symbol| !symbol.src.is_some_and(|src| sheet.locked.contains(&src));
    let is_part = |symbol: &Symbol| symbol.def.is_some_and(|def| !sheet.library[def].power);
    let parts = sheet.symbols.iter().enumerate().filter(|(_, symbol)| is_part(symbol));
    let parts: BTreeSet<usize> = parts.map(|(n, _)| n).collect();
    let groups = Groups::of(&page, nets, &parts, None, &found(&page)).names;
    let named: BTreeSet<&str> = request
        .nets
        .iter()
        .flat_map(|net| &net.pins)
        .map(|pin| &*pin.part)
        .collect();
    let of = |n: &usize| groups.get(&sheet.symbols[*n].uuid);
    let is_named = |n: &&usize| named.contains(page.reference(&sheet.symbols[**n]));
    let touched: BTreeSet<_> = parts.iter().filter(is_named).filter_map(of).collect();
    let whole = parts
        .iter()
        .filter(|n| of(n).is_some_and(|group| touched.contains(group)) || is_named(n));
    let whole = whole.map(|&n| &sheet.symbols[n]).filter(|symbol| is_free(symbol));
    let mut again = request.again.clone();
    for reference in whole.map(|symbol| page.reference(symbol)) {
        if !again.iter().any(|one| **one == *reference) {
            again.push(reference.into());
        }
    }
    again
}
