//! The first sheet of a project as a block diagram: a box for each sheet, with what it does, and the signals between
//! them as wires from pin to pin.
//!
//! Circuits are drawn a sheet at a time, and what goes on on another sheet has a global label there. This makes a
//! hierarchy of them: such labels become hierarchical ones, their sheets get pins, and those are joined on the first
//! sheet. It can be done again once there are more sheets or more signals.
//!
//! In reading order:
//! - this file: what goes in and what comes out.
//! - `lowering`: parts of the first sheet on a sheet of their own, as the diagram needs that one.
//! - `signals`: what goes from sheet to sheet, and which way.
//! - `columns`: which box stands beside which.
//! - `rows`: how high the boxes are and where their pins stand, so that wires run straight.
//! - `kinds`: what blocks are for, and their colours.
//! - `wires`: the wires between the columns, and the names of what has none.
//! - `places`: where the columns stand on the paper.
//! - `boxes`: what the boxes of sheets say, their colours and places.
//! - `drawing`: the commands for all of that.
//! - `cover`: the sheet with the title and the contents of the project.
//! - `proof`: that the same pins are joined as before.

mod boxes;
mod columns;
mod cover;
mod drawing;
mod kinds;
mod lowering;
mod places;
mod proof;
mod rows;
mod signals;
mod wires;

use std::sync::Arc;

use ecad_edit::TitleLine;
use ecad_edit::schematic::Command;
use ecad_model::{Schematic, WireHops};

use crate::Error;
use crate::drawing::unfit;
use crate::writing::Written;

pub use boxes::said_of_sheet;
pub use cover::Cover;
pub use kinds::BlockKind;
pub use signals::first_sheet_parts;

/// What the sheet with the title and the contents of the project is called.
pub const COVER: &str = "Cover";

/// What the block diagram is to say.
#[derive(Clone, Debug, Default)]
pub struct BlockDiagram {
    /// What sheets do, in a line each, by their names. Those it leaves out keep what their boxes say.
    pub about: Vec<(Arc<str>, Arc<str>)>,
    /// What sheets are for, by their names, which gives their boxes a colour. The others keep theirs.
    pub kinds: Vec<(Arc<str>, BlockKind)>,
    /// What the cover is to say. Without it one that is there only gets its list of sheets brought up to date.
    pub cover: Option<Cover>,
    /// The name of a new sheet for the parts that stand on the first one, if there are any.
    pub lower_to: Option<Arc<str>>,
    /// Lines for the title blocks of the diagram and the cover.
    pub title: Vec<(TitleLine, Arc<str>)>,
}

/// The finished diagram. Nothing of it is in the schematic yet.
#[derive(Clone, Debug)]
pub struct DrawnDiagram {
    pub commands: Vec<Command>,
    /// The schematic with it.
    pub schematic: Schematic,
    /// The names of the signals between the sheets.
    pub signals: Vec<Arc<str>>,
    /// Those that a name joins on the diagram, as their boxes don't stand side by side.
    pub by_name: Vec<Arc<str>>,
    /// Those that weren't joined before, as one sheet had them by a global label and another by its pin.
    pub joined: Vec<Arc<str>>,
    /// Nets that have another whole name now: what it was, and what it is.
    pub renamed: Vec<(Arc<str>, Arc<str>)>,
}

/// Makes the first sheet a block diagram of the sheets on it, and the cover if one is wanted. Nothing is drawn if any
/// other pins would be joined by it.
pub fn block_diagram(schematic: &Schematic, wanted: &BlockDiagram) -> Result<DrawnDiagram, Error> {
    let mut written = Written::on(schematic);
    // Later diagrams leave it as it is by then, as somebody may have chosen that.
    if schematic.wire_hops == WireHops::Off && !drawing::is_drawn(schematic) {
        written.run(Command::WireHops(WireHops::Medium))?;
    }
    match &wanted.lower_to {
        _ if first_sheet_parts(schematic).is_empty() => {}
        Some(name) => lowering::lower(&mut written, name)?,
        None => return unfit("The first sheet has parts on it, and a block diagram needs it to itself."),
    }
    if wanted.cover.is_some() {
        cover::add(&mut written)?;
    }
    let (diagram, mut done) = diagram(&written.schematic, wanted)?;
    diagram
        .commands
        .into_iter()
        .try_for_each(|command| written.run(command))?;
    cover::set_title(&mut written, &wanted.title)?;
    cover::fill(&mut written, wanted.cover.as_ref())?;
    done.renamed = proof::renamed(schematic, &written.schematic);
    done.commands = written.commands;
    done.schematic = written.schematic;
    Ok(done)
}

/// Draws the diagram itself.
fn diagram(schematic: &Schematic, wanted: &BlockDiagram) -> Result<(Written, DrawnDiagram), Error> {
    let mut signals = signals::read(schematic)?;
    let cover = signals.take_cover(schematic);
    let columns = columns::columns(&signals);
    // What the pins say decides how wide the boxes are, and that how many lines they need.
    let widths = places::box_widths(&signals, &rows::rows(&signals, &columns, 1));
    let about: Vec<(String, i32)> = (0..signals.boxes.len())
        .map(|one| {
            let says = about(schematic, wanted, signals.boxes[one].instance);
            let narrowest = widths.values().copied().min().unwrap_or_default();
            let wide = widths.get(&columns.column[one]).copied();
            drawing::in_lines(&says, wide.unwrap_or(narrowest))
        })
        .collect();
    let head = about.iter().map(|(_, rows)| *rows).max().unwrap_or(1);
    let rows = rows::rows(&signals, &columns, head);
    let wires = wires::wires(&signals, &rows);
    let Some(places) = places::places(&signals, &rows, &wires) else {
        return unfit("The block diagram has no room on A0 paper. Put sheets that belong together below one sheet.");
    };
    let written = drawing::draw(
        schematic,
        &drawing::Diagram {
            signals: &signals,
            rows: &rows,
            wires: &wires,
            places: &places,
            kinds: &wanted.kinds,
            about: &about.into_iter().map(|(says, _)| says).collect::<Vec<_>>(),
            cover,
        },
    )?;
    proof::compare(schematic, &written.schematic, &signals)?;
    let name = |signal: &usize| signals.all[*signal].name.clone();
    let done = DrawnDiagram {
        signals: signals.all.iter().map(|signal| signal.name.clone()).collect(),
        by_name: wires.by_name.iter().map(name).collect(),
        joined: signals.newly_joined(),
        renamed: Vec::new(),
        commands: Vec::new(),
        schematic: Schematic::default(),
    };
    Ok((written, done))
}

/// What a box is to say: what is asked for, or else what it says now.
fn about(schematic: &Schematic, wanted: &BlockDiagram, instance: usize) -> String {
    let name = &schematic.instances[instance].name;
    let asked = wanted.about.iter().find(|(sheet, _)| sheet.eq_ignore_ascii_case(name));
    asked.map_or_else(|| said_of_sheet(schematic, instance), |(_, says)| says.to_string())
}
