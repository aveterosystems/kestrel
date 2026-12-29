//! From the request to the finished drawing.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_edit::PageSetting;
use ecad_edit::schematic::{Command, Setting, SheetItem};
use ecad_model::{LabelKind, PortShape, Schematic};
use ecad_nets::{Item, Nets, Page};

use crate::anchors;
use crate::circuit::{Reading, marked, read, whole_blocks};
use crate::figures::figures;
use crate::grouping::by_group;
use crate::layout::{self, Places, Spot};
use crate::panels::{self, Settling, found};
use crate::patch::Patch;
use crate::quiet_names::{is_only_names, name_wires};
use crate::readable::Beside;
use crate::squares::Cell;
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
///
/// Nothing new lies on anything else. Where a block on the sheet has no room for what is to be joined there, all of that
/// block is drawn again, which [`Drawing::moved`] says.
pub fn arrange(schematic: &Schematic, request: &Request, watch: Watch) -> Result<Drawing, Error> {
    watch.check()?;
    let nets = Nets::build(schematic);
    let instance = schematic
        .instances
        .iter()
        .position(|i| i.sheet == request.sheet as usize);
    let before = instance.map_or(0, |instance| figures(schematic, &nets, instance).overlaps);
    if is_only_names(schematic, &nets, request) {
        // The blocks stay as they are, unless a name has no room or joins something after all.
        let drawing = after(Written::on(schematic), request, None, watch);
        let is_quiet = |drawing: &Drawing| {
            drawing.unnamed.is_empty() && drawing.commands.len() <= 1 && drawing.figures.overlaps <= before
        };
        if let Some(drawing) = drawing.ok().filter(is_quiet) {
            return Ok(drawing);
        }
    }
    let drawing = once(schematic, request, watch)?;
    if drawing.figures.overlaps <= before {
        return Ok(drawing);
    }
    let wider = Request {
        again: whole_blocks(schematic, &nets, request),
        ..request.clone()
    };
    if wider.again.len() == request.again.len() {
        return Ok(drawing);
    }
    let mut other = match once(schematic, &wider, watch) {
        Ok(other) if other.figures.overlaps < drawing.figures.overlaps => other,
        Err(Error::Stopped) => return Err(Error::Stopped),
        _ => return Ok(drawing),
    };
    other.moved = wider
        .again
        .into_iter()
        .filter(|part| !request.again.contains(part))
        .collect();
    Ok(other)
}

/// Draws a request. On a sheet that has all its blocks in frames these make room for what is to be drawn, and share the
/// sheet anew afterwards. An empty sheet is one of those, if the request has blocks.
fn once(schematic: &Schematic, request: &Request, watch: Watch) -> Result<Drawing, Error> {
    let mut before = Written::on(schematic);
    everywhere(&mut before, request)?;
    let labelled = before.schematic.clone();
    let instance = labelled
        .instances
        .iter()
        .position(|i| i.sheet == request.sheet as usize);
    let page = instance.and_then(|instance| Page::new(&labelled, instance));
    let found = page.as_ref().map(found).unwrap_or_default();
    let has_blocks = !found.panels.is_empty() || request.parts.iter().any(|part| part.group.is_some());
    let Some(page) = page.filter(|_| found.is_whole() && has_blocks) else {
        return after(before, request, None, watch);
    };
    let settling = Settling::of(&found, &page.sheet().title);
    if !found.panels.is_empty() {
        panels::spread(&mut before, request.sheet, &found)?;
    }
    after(before, request, Some(settling), watch)
}

/// The same after some commands.
fn after(before: Written, request: &Request, settling: Option<Settling>, watch: Watch) -> Result<Drawing, Error> {
    let mut reading = read(&before.schematic, request, None, settling)?;
    let steps = std::iter::zip(before.commands, before.outcomes);
    reading.loose.steps.splice(0..0, steps);
    finished(&before.schematic, request, reading, watch)
}

/// Lets the labels of nets that are to go on on other sheets hold there. In a KiCad file only a global label does.
fn everywhere(written: &mut Written, request: &Request) -> Result<(), Error> {
    let named = |text: &str| {
        let mut nets = request.nets.iter().filter(|net| net.everywhere);
        nets.any(|net| net.name.as_deref() == Some(&*ecad_nets::unescape(text)))
    };
    let Some(sheet) = written.schematic.sheets.get(request.sheet as usize) else {
        return Ok(());
    };
    let labels = sheet.labels.iter().enumerate();
    let labels = labels.filter(|(_, label)| label.kind == LabelKind::Local && named(&label.text));
    let items = labels.map(|(n, _)| SheetItem {
        sheet: request.sheet,
        item: Item::Label(n as u32),
    });
    let items: Vec<SheetItem> = items.collect();
    if items.is_empty() {
        return Ok(());
    }
    written.run(Command::Set {
        items,
        to: Setting::Label(LabelKind::Global(PortShape::Passive)),
    })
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

/// Places beyond any paper, each in a row of its own with much room beside it and above it, for blocks that get their
/// places on the sheet once everything is drawn.
fn parked(patches: &[Patch]) -> Vec<Cell> {
    const AWAY: Cell = Cell::new(1_600, 0);
    const APART: i32 = 600;
    let of = |(n, patch): (usize, &Patch)| AWAY + Cell::new(0, (n as i32 + 1) * APART) - patch.area().min;
    patches.iter().enumerate().map(of).collect()
}

/// Puts patches on the sheet, and proves that they join what they should.
fn finish(request: &Request, reading: &Reading, beside: Beside, patches: Vec<Patch>) -> Result<(Written, Nets), Error> {
    let page = Page {
        schematic: &reading.loose.schematic,
        instance: reading.instance,
        nets: None,
    };
    let (patches, spots): (Vec<Patch>, Vec<Spot>) =
        by_group(reading, &page, &request.notes, patches).into_iter().unzip();
    let places = if reading.settling.is_some() {
        parked(&patches)
    } else {
        let mut standing = layout::standing(&page, reading);
        standing.extend(beside.patch.rooms());
        let places = Places {
            circuit: &reading.circuit,
            patches: &patches,
            spots: &spots,
            standing: &standing,
            sections: reading.sections.as_ref(),
        };
        places.on(ecad_nets::paper(&page.sheet().title.paper))?
    };
    let again = &reading.loose.chosen;
    let mut drawing = beside.patch;
    let flags = anchors::flags(&reading.circuit, &page, &reading.nets, again, &beside.nets);
    drawing.marks.extend(flags);
    let mut more = Vec::new();
    for ((patch, spot), by) in std::iter::zip(patches, spots).zip(places) {
        let patch = patch.moved(by);
        more.extend(spot.into.map(|name| (name, patch.area())));
        drawing.add(patch);
    }
    let mut written = write(request.sheet, reading, &drawing)?;
    if let Some(settling) = &reading.settling {
        let new = |name: &Arc<str>| request.parts.iter().any(|part| part.group.as_ref() == Some(name));
        let is_there = |note: &&(Arc<str>, Arc<str>)| settling.was.contains_key(&note.0) || !new(&note.0);
        let notes: Vec<_> = request.notes.iter().filter(is_there).cloned().collect();
        panels::settle(&mut written, request.sheet, reading.instance, settling, &notes, &more)?;
    }
    for (line, text) in &request.title {
        written.run(Command::Page {
            sheets: vec![request.sheet],
            to: PageSetting::Line(*line, text.clone()),
        })?;
    }
    name_wires(&mut written, request.sheet, reading)?;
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
    reading.joins.check(&written.schematic, &nets, &written.who)?;
    Ok((written, nets))
}
