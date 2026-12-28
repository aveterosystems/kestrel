//! What can be done to a schematic.
//!
//! `mod` holds the commands. `arrange` moves, turns, mirrors and aligns, `displaced` does so with texts that begin
//! somewhere else, and `delete` takes away. `copy` duplicates and pastes. `setting` changes properties, `fields` those that are texts. `draw` adds wires, labels
//! and drawings, `place` symbols and `sheets` sheets. `number` gives parts their numbers, in the way `counting`
//! works out.

mod arrange;
mod copy;
mod counting;
mod delete;
mod displaced;
mod draw;
mod fields;
mod number;
mod place;
mod setting;
mod sheets;

use std::fmt;
use std::sync::Arc;

use ecad_model::*;

use super::change::Change;
use super::draft::Draft;
use super::item::SheetItem;
use super::wiring::{Corners, tidy_all};
use crate::page::{self, PageSetting};
use crate::{Axis, CheckEdit, Edge};

pub use copy::{Clipboard, References};
pub use counting::{Count, Order};
pub use draw::New;
pub use fields::FieldSetting;
pub use number::{Numbering, Parts};
pub use place::NewSymbol;
pub use setting::Setting;
pub use sheets::{NewSheet, SheetSource};

/// One change to a schematic. Places are on the sheet, in nanometres.
///
/// Locked items are left alone and named in [`Outcome::locked`], except by `Lock`.
#[derive(Clone, Debug)]
pub enum Command {
    Move {
        items: Vec<SheetItem>,
        by: Point,
        wires: Wires,
    },
    /// Moves the end that a wire has at a place, with the others there. The rest of the wires stays.
    MoveCorner {
        wire: SheetItem,
        at: Point,
        by: Point,
    },
    /// A quarter turn.
    Turn {
        items: Vec<SheetItem>,
        clockwise: bool,
        about: Pivot,
        wires: Wires,
    },
    /// Along `X` left and right change places, and along `Y` top and bottom.
    Mirror {
        items: Vec<SheetItem>,
        along: Axis,
        about: Pivot,
        wires: Wires,
    },
    /// Deleting a dot joins the wires that go straight on there, and a field is hidden, as in KiCad.
    Delete {
        items: Vec<SheetItem>,
    },
    /// Takes the stretch between two places out of a wire or a bus.
    BreakWire {
        wire: SheetItem,
        from: Point,
        to: Point,
    },
    Duplicate {
        items: Vec<SheetItem>,
        by: Point,
        references: References,
    },
    /// Puts what was copied on a sheet, moved by `by` from where it was.
    Paste {
        clipboard: Arc<Clipboard>,
        sheet: u32,
        by: Point,
        references: References,
    },
    /// Files of KiCad 10 cannot hold this, so it lasts as long as the schematic is open.
    Lock {
        items: Vec<SheetItem>,
        locked: bool,
    },
    /// Symbols go by their places, and what has a size by its sides. Locked items stay, and the others then go
    /// by them alone.
    Align {
        items: Vec<SheetItem>,
        to: Edge,
        wires: Wires,
    },
    /// Items that do not have the setting stay as they are.
    Set {
        items: Vec<SheetItem>,
        to: Setting,
    },
    /// Gives each item a setting of its own, in one step. This is how texts that were found are replaced.
    Replace(Vec<(SheetItem, Setting)>),
    /// Draws things and puts dots where they belong.
    Add {
        sheet: u32,
        new: Vec<New>,
    },
    /// Puts dots where they belong and only there, and joins pieces of wire, on a whole sheet.
    Tidy {
        sheet: u32,
    },
    Number(Numbering),
    /// Puts a question mark in place of the numbers of parts.
    ClearNumbers(Parts),
    AddSheet(Box<NewSheet>),
    /// Lets child sheets stand for another file, on which `to` says more. What they stood for is not deleted.
    UseSheet {
        child: SheetItem,
        to: SheetSource,
    },
    /// Gives the file of a sheet another name. It is written anew under that name, and the old file stays.
    RenameFile {
        sheet: u32,
        file: Arc<str>,
    },
    /// Changes the page number of one use of a sheet, a place in [`Schematic::instances`].
    SetPage {
        instance: usize,
        page: Arc<str>,
    },
    /// Changes the size of the page of some sheets, or a line of their title blocks.
    Page {
        sheets: Vec<u32>,
        to: PageSetting,
    },
    /// Accepts findings, or says how bad a kind of them is.
    Checks(CheckEdit),
    /// How wires cross on every sheet of the project.
    WireHops(WireHops),
    /// Another command, with fields of symbols that begin so far from their places, as on a sheet that draws them
    /// there. Those that it leaves alone stay at their places.
    Displaced {
        fields: Vec<(SheetItem, Point)>,
        command: Box<Command>,
    },
}

/// What becomes of the wires on things that move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wires {
    /// They stay, and may come loose.
    Leave,
    /// They stretch.
    Follow(Corners),
}

/// What items turn about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pivot {
    /// All of them about one place.
    Point(Point),
    /// Each about itself: a symbol, label or text about its own place, anything else about its middle.
    Each,
}

/// The schematic after a command.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub schematic: Schematic,
    /// What the command touched. Empty when all it was asked for was so already or locked.
    pub change: Change,
    /// Items it left alone because they are locked.
    pub locked: Vec<SheetItem>,
}

/// Why a command cannot be carried out.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The schematic has no such item, so the selection is of an older one.
    NoItem(SheetItem),
    NoSheet(u32),
    /// Anything else, in a sentence for the user.
    Unfit(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoItem(item) => write!(f, "Sheet {} has no {:?}.", item.sheet, item.item),
            Self::NoSheet(n) => write!(f, "The schematic has no sheet {n}."),
            Self::Unfit(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

impl Command {
    /// The schematic as it would be after this command. The schematic itself stays as it is, so this is also the
    /// preview of a drag, made anew from the same schematic for every frame.
    pub fn on(&self, schematic: &Schematic) -> Result<Outcome, Error> {
        let mut draft = Draft::new(schematic);
        self.carry_out(&mut draft)?;
        draft.finish()
    }

    fn carry_out(&self, to: &mut Draft) -> Result<(), Error> {
        match self {
            Self::Move { items, by, wires } => arrange::shift(to, items, *by, *wires)?,
            Self::MoveCorner { wire, at, by } => arrange::move_corner(to, *wire, *at, *by)?,
            Self::Turn {
                items,
                clockwise,
                about,
                wires,
            } => arrange::turn(to, items, *clockwise, *about, *wires)?,
            Self::Mirror {
                items,
                along,
                about,
                wires,
            } => arrange::mirror(to, items, *along, *about, *wires)?,
            Self::Align { items, to: edge, wires } => arrange::align(to, items, *edge, *wires)?,
            Self::Lock { items, locked } => arrange::lock(to, items, *locked)?,
            Self::Delete { items } => delete::delete(to, items)?,
            Self::BreakWire { wire, from, to: end } => delete::break_wire(to, *wire, *from, *end)?,
            Self::Duplicate { items, by, references } => copy::duplicate(to, items, *by, *references)?,
            Self::Paste {
                clipboard,
                sheet,
                by,
                references,
            } => clipboard.paste(to, *sheet, *by, *references)?,
            Self::Set { items, to: setting } => setting::set(to, items, setting)?,
            Self::Replace(settings) => {
                for (item, setting) in settings {
                    setting::set(to, &[*item], setting)?;
                }
            }
            Self::Add { sheet, new } => draw::add(to, *sheet, new)?,
            Self::Tidy { sheet } => tidy_all(to.sheet(*sheet)?),
            Self::Number(numbering) => numbering.carry_out(to)?,
            Self::ClearNumbers(parts) => number::clear(to, parts)?,
            Self::AddSheet(new) => sheets::add(to, new)?,
            Self::UseSheet { child, to: source } => sheets::use_sheet(to, *child, source)?,
            Self::RenameFile { sheet, file } => sheets::rename_file(to, *sheet, file)?,
            Self::SetPage { instance, page } => sheets::set_page(to, *instance, page)?,
            Self::Page { sheets, to: setting } => {
                for &sheet in sheets {
                    setting
                        .put_on_sheet(&mut to.sheet(sheet)?.title)
                        .map_err(Error::Unfit)?;
                }
            }
            Self::Checks(edit) => edit.change(Arc::make_mut(&mut to.checks)),
            Self::WireHops(hops) => to.wire_hops = *hops,
            Self::Displaced { fields, command } => displaced::carry_out(to, fields, command)?,
        }
        Ok(())
    }

    /// What to call it, as in "Undo move".
    pub fn name(&self) -> &'static str {
        match self {
            Self::Move { .. } => "Move",
            Self::MoveCorner { .. } => "Move corner",
            Self::Turn { .. } => "Rotate",
            Self::Mirror { .. } => "Mirror",
            Self::Delete { .. } => "Delete",
            Self::BreakWire { .. } => "Break wire",
            Self::Duplicate { .. } => "Duplicate",
            Self::Paste { .. } => "Paste",
            Self::Lock { locked: true, .. } => "Lock",
            Self::Lock { .. } => "Unlock",
            Self::Align { .. } => "Align",
            Self::Set {
                to: Setting::Shape(_), ..
            } => "Reshape",
            Self::Set { .. } => "Change properties",
            Self::Replace(_) => "Replace",
            Self::Add { .. } => "Add",
            Self::Tidy { .. } => "Tidy wires",
            Self::Number(_) => "Number parts",
            Self::ClearNumbers(_) => "Clear numbers",
            Self::AddSheet(_) => "Add sheet",
            Self::UseSheet { .. } => "Change sheet file",
            Self::RenameFile { .. } => "Rename sheet file",
            Self::SetPage { .. } => "Change page number",
            Self::Page { .. } => page::NAME,
            Self::Checks(edit) => edit.name(),
            Self::WireHops(_) => "Change wire hops",
            Self::Displaced { command, .. } => command.name(),
        }
    }
}
