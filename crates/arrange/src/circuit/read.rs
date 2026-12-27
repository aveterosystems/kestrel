//! From the schematic and the request to the circuit.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Net, Nets, Page};

use super::asking::Asking;
use super::before::{Before, pins_of};
use super::kinds::Supplies;
use super::loosen::{Loose, loosen};
use super::on_sheet::beginnings;
use super::pieces::{number_parts, pieces_of};
use super::titles::Groups;
use super::wire_looks::WireLooks;
use super::{Circuit, Joins, Kept, Note, Piece};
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

impl Reading {
    /// What the group of a piece covers, if that stays on the sheet.
    pub fn stands_at(&self, piece: &Piece) -> Option<Area> {
        let group = piece.group.as_ref().filter(|group| group.title.is_none())?;
        self.standing.get(&group.name).copied()
    }
}

/// Reads what a request means on a schematic. `only` are symbols that change their places and nothing else, for a request
/// that asks for nothing.
pub(crate) fn read(schematic: &Schematic, request: &Request, only: Option<&BTreeSet<usize>>) -> Result<Reading, Error> {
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
    let sections = only.map(|only| Sections::of(&page, only));
    let (loose, groups) = loop {
        let groups = Groups::of(&page, &nets, &all, sections.as_ref());
        let rewritten = if only.is_some() { &[][..] } else { &groups.titles };
        let loose = loosen(&page, &nets, &all, &cut, &joined, rewritten)?;
        if loose.stuck.is_empty() {
            break (loose, groups);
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
    let circuit = asking.circuit(&after, &now)?;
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
        moved: moved.into_iter().collect(),
        loose,
    })
}
