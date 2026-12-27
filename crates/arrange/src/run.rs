//! From the request to the finished drawing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ecad_model::Schematic;
use ecad_nets::{Nets, Page};

use crate::anchors;
use crate::circuit::{Reading, read};
use crate::drawing::unfit;
use crate::figures::figures;
use crate::layout;
use crate::patch::Patch;
use crate::readable::Beside;
use crate::squares::{Area, Cell, STEP};
use crate::writing::{TITLE, Written, write};
use crate::{Drawing, Error, Request, Watch};
use crate::{plain, readable};

/// Draws what the request asks for. The schematic itself stays as it is.
///
/// Whatever the drawing looks like, the nets of the schematic with it have been compared with what was asked for.
/// The same request on the same schematic always gives the same drawing.
pub fn arrange(schematic: &Schematic, request: &Request, watch: Watch) -> Result<Drawing, Error> {
    watch.check()?;
    let reading = read(schematic, request)?;
    let (written, nets) = draw(request, &reading, watch)?;
    let references = std::iter::zip(&request.parts, &reading.names);
    Ok(Drawing {
        figures: figures(&written.schematic, &nets, reading.instance),
        references: references
            .map(|(part, name)| (part.reference.clone(), name.clone()))
            .collect(),
        moved: reading.moved,
        unnamed: unnamed(request, &nets, reading.instance),
        commands: written.commands,
        outcomes: written.outcomes,
        schematic: written.schematic,
    })
}

/// The names of a request that nothing on the sheet has.
fn unnamed(request: &Request, nets: &Nets, instance: usize) -> Vec<Arc<str>> {
    let here = nets.groups().iter().filter(|group| group.instance as usize == instance);
    let names: BTreeSet<String> = here.map(|group| ecad_nets::unescape(&group.local)).collect();
    let asked = request.nets.iter().filter_map(|net| net.name.clone());
    asked.filter(|name| !names.contains(&**name)).collect()
}

/// The readable drawing, or the plain one if that doesn't hold.
fn draw(request: &Request, reading: &Reading, watch: Watch) -> Result<(Written, Nets), Error> {
    for may_join in [true, false] {
        let Some(readable) = readable::draw(reading, may_join, watch)? else {
            break;
        };
        match finish(request, reading, readable.beside, readable.patches) {
            Err(Error::Unfit(_)) => {}
            done => return done,
        }
    }
    finish(request, reading, Beside::default(), plain::patches(&reading.circuit))
}

/// Puts patches on the sheet, and proves that they join what they should.
fn finish(request: &Request, reading: &Reading, beside: Beside, patches: Vec<Patch>) -> Result<(Written, Nets), Error> {
    let page = Page {
        schematic: &reading.loose.schematic,
        instance: reading.instance,
        nets: None,
    };
    let (patches, near) = by_group(reading, patches);
    let again = &reading.loose.chosen;
    let mut standing = layout::standing(&page, again);
    standing.extend(beside.patch.rooms());
    let places = layout::places(&reading.circuit, &patches, &near, &page, &standing);
    let places = places.map_err(|needed| Error::NoRoom { needed })?;
    let mut drawing = beside.patch;
    let flags = anchors::flags(&reading.circuit, &page, &reading.nets, again, &beside.nets);
    drawing.marks.extend(flags);
    for (patch, by) in std::iter::zip(patches, places) {
        drawing.add(patch.moved(by));
    }
    let written = write(request.sheet, reading, &drawing)?;
    let nets = Nets::build(&written.schematic);
    if reading.joins.hold_in(&written.schematic, &nets, &written.who) {
        Ok((written, nets))
    } else {
        unfit("Couldn't draw these connections without changing others.")
    }
}

/// Puts the patches of each group together under its name. The others stay by themselves, but those of a group that
/// is on the sheet already go near it.
fn by_group(reading: &Reading, patches: Vec<Patch>) -> (Vec<Patch>, Vec<Option<Area>>) {
    let circuit = &reading.circuit;
    let mut order: Vec<Option<Arc<str>>> = Vec::new();
    let mut groups: BTreeMap<Option<Arc<str>>, Vec<Patch>> = BTreeMap::new();
    for patch in patches {
        let group = patch
            .symbols
            .first()
            .and_then(|s| circuit.pieces[s.piece].group.clone());
        if !order.contains(&group) {
            order.push(group.clone());
        }
        groups.entry(group).or_default().push(patch);
    }
    let mut all = Vec::new();
    for name in order {
        let patches = groups.remove(&name).unwrap_or_default();
        let there = name.as_ref().and_then(|name| reading.standing.get(name).copied());
        match name {
            Some(name) if there.is_none() => all.push((under_title(&name, patches), None)),
            _ => all.extend(patches.into_iter().map(|patch| (patch, there))),
        }
    }
    all.into_iter().unzip()
}

/// Sets patches in rows that make a shape a little wider than high, with a name above them.
fn under_title(name: &Arc<str>, patches: Vec<Patch>) -> Patch {
    const APART: i32 = 4;
    let areas: Vec<Area> = patches.iter().map(Patch::area).collect();
    let room: i32 = areas.iter().map(|a| (a.size().x + APART) * (a.size().y + APART)).sum();
    let widest = areas.iter().map(|a| a.size().x).max().unwrap_or(0);
    let width = widest.max((f64::from(room) * 1.6).sqrt() as i32);
    let mut whole = Patch::default();
    let (mut corner, mut high) = (Cell::default(), 0);
    for (patch, area) in std::iter::zip(patches, areas) {
        let size = area.size();
        if corner.x > 0 && corner.x + size.x > width {
            corner = Cell::new(0, corner.y + high + APART);
            high = 0;
        }
        whole.add(patch.moved(corner - area.min));
        corner.x += size.x + APART;
        high = high.max(size.y);
    }
    let at = Cell::new(0, -3);
    let letters = name.chars().count() as i64 * TITLE;
    whole.titles.push((name.clone(), at));
    whole.solid.push(Area {
        min: at - Cell::new(0, 2),
        max: at + Cell::new((letters / STEP) as i32, 0),
    });
    whole
}
