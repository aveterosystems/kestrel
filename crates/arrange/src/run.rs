//! From the request to the finished drawing.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::Schematic;
use ecad_nets::{Nets, Page};

use crate::anchors;
use crate::circuit::{Reading, marked, read};
use crate::drawing::unfit;
use crate::figures::figures;
use crate::grouping::by_group;
use crate::layout::{self, Places, Spot};
use crate::patch::Patch;
use crate::readable::Beside;
use crate::writing::{Written, write};
use crate::{Drawing, Error, Request, Watch};
use crate::{plain, readable};

/// The most parts that are drawn as one piece, about what fits on a page beside others.
const LARGE: usize = 36;
/// The same where there is little room.
const SMALL: usize = 12;

/// Draws what the request asks for. The schematic itself stays as it is.
///
/// Whatever the drawing looks like, the nets of the schematic with it have been compared with what was asked for.
/// The same request on the same schematic always gives the same drawing.
pub fn arrange(schematic: &Schematic, request: &Request, watch: Watch) -> Result<Drawing, Error> {
    watch.check()?;
    finished(schematic, request, read(schematic, request, None)?, watch)
}

/// Draws what was read.
pub(crate) fn finished(
    schematic: &Schematic,
    request: &Request,
    reading: Reading,
    watch: Watch,
) -> Result<Drawing, Error> {
    let (written, nets) = draw(request, &reading, watch)?;
    let references = std::iter::zip(&request.parts, &reading.names);
    let page = |schematic| Page {
        schematic,
        instance: reading.instance,
        nets: None,
    };
    let marked = marked(request, &reading.names, &page(schematic), &page(&written.schematic))?;
    Ok(Drawing {
        marked,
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
///
/// What was on the sheet has to fit in the room that it has, so it's also tried in smaller pieces.
fn draw(request: &Request, reading: &Reading, watch: Watch) -> Result<(Written, Nets), Error> {
    let mut first = None;
    let mut way = Some((true, LARGE));
    while let Some((may_join, most)) = way {
        let Some(readable) = readable::draw(reading, may_join, most, watch)? else {
            break;
        };
        let why = match finish(request, reading, readable.beside, readable.patches) {
            Err(why) => why,
            done => return done,
        };
        way = match why {
            Error::Unfit(_) => may_join.then_some((false, most)),
            Error::NoRoom { .. } | Error::Hemmed(_) if reading.kept.is_some() && most == LARGE => {
                Some((may_join, SMALL))
            }
            _ => return Err(first.unwrap_or(why)),
        };
        first = first.or(Some(why));
    }
    if let Some(why) = first.take_if(|_| reading.kept.is_some()) {
        return Err(why);
    }
    let plain = finish(request, reading, Beside::default(), plain::patches(&reading.circuit));
    // What kept the better drawing from holding says more.
    plain.map_err(|why| first.unwrap_or(why))
}

/// Puts patches on the sheet, and proves that they join what they should.
fn finish(request: &Request, reading: &Reading, beside: Beside, patches: Vec<Patch>) -> Result<(Written, Nets), Error> {
    let page = Page {
        schematic: &reading.loose.schematic,
        instance: reading.instance,
        nets: None,
    };
    let (patches, spots): (Vec<Patch>, Vec<Spot>) = by_group(reading, &page, patches).into_iter().unzip();
    let mut standing = layout::standing(&page, reading);
    standing.extend(beside.patch.rooms());
    let places = Places {
        circuit: &reading.circuit,
        patches: &patches,
        spots: &spots,
        standing: &standing,
        sections: reading.sections.as_ref(),
    };
    let places = places.on(ecad_nets::paper(&page.sheet().title.paper))?;
    let again = &reading.loose.chosen;
    let mut drawing = beside.patch;
    let flags = anchors::flags(&reading.circuit, &page, &reading.nets, again, &beside.nets);
    drawing.marks.extend(flags);
    for (patch, by) in std::iter::zip(patches, places) {
        drawing.add(patch.moved(by));
    }
    let mut written = write(request.sheet, reading, &drawing)?;
    let nets = Nets::build(&written.schematic);
    if let Some(kept) = &reading.kept {
        let page = Page {
            schematic: &written.schematic,
            ..page
        };
        kept.check(&page, &nets)?;
    }
    if let Some(looks) = &reading.looks {
        let now = Page {
            schematic: &written.schematic,
            ..page
        };
        for command in looks.commands(&now, &nets, request.sheet, &page.sheet().wires) {
            written.run(command)?;
        }
    }
    if reading.joins.hold_in(&written.schematic, &nets, &written.who) {
        Ok((written, nets))
    } else {
        unfit("Couldn't draw these connections without changing others.")
    }
}
