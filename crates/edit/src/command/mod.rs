//! What can be done to a board.
//!
//! `mod` holds the commands and carries out the plain ones. `draft` keeps track of what a command touches,
//! `units` finds what belongs together and what is locked, `arrange` aligns and spaces, `setting` changes
//! one property, `add` checks and adds new items, `update` brings parts and nets up to date, `copy` duplicates and pastes, and `foreign` makes what
//! comes from another board fit.

mod add;
mod arrange;
mod copy;
mod draft;
mod foreign;
mod setting;
mod units;
mod update;

use std::fmt;
use std::sync::Arc;

use ecad_model::*;

use crate::bounds::{around, body};
use crate::change::Change;
use crate::item::{Axis, Item};
use crate::motion::Motion;
use draft::Draft;
use units::Units;

pub use add::New;
pub use copy::Clipboard;
pub use setting::Setting;
pub use units::movable;
pub(crate) use update::add_net;
pub use update::{PadUpdate, PartUpdate, Update};

/// One change to a board. Places are on the board, in nanometres, and angles in degrees, anticlockwise.
///
/// Locked items are left alone and named in [`Outcome::locked`], except where a command says otherwise.
#[derive(Clone, Debug)]
pub enum Command {
    Move {
        items: Vec<Item>,
        by: Point,
    },
    Rotate {
        items: Vec<Item>,
        angle: f64,
        about: Pivot,
    },
    /// To the other side of the board, left to right, as KiCad does unless told otherwise.
    TurnOver {
        items: Vec<Item>,
        about: Pivot,
    },
    Delete {
        items: Vec<Item>,
    },
    /// The copies are not locked, whatever they are copies of.
    Duplicate {
        items: Vec<Item>,
        by: Point,
    },
    /// What was copied, moved by `by` from where it was.
    Paste {
        clipboard: Arc<Clipboard>,
        by: Point,
    },
    Lock {
        items: Vec<Item>,
        locked: bool,
    },
    /// Locked items stay, and the others then go by them alone.
    Align {
        items: Vec<Item>,
        to: Edge,
    },
    /// Makes the gaps equal and leaves the two outermost items where they are.
    Space {
        items: Vec<Item>,
        along: Axis,
    },
    /// Items that do not have the setting stay as they are.
    Set {
        items: Vec<Item>,
        to: Setting,
    },
    Add(Vec<New>),
    /// What a new track leads to: it comes, and what it replaces goes.
    Route {
        remove: Vec<Item>,
        add: Vec<New>,
    },
    /// Makes parts and nets as the schematic has them, locked or not.
    Update(Arc<Update>),
}

/// What items turn about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pivot {
    /// All of them about one place.
    Point(Point),
    /// Each about itself: a part, via or text about its own place, anything else about its middle.
    Each,
}

/// Where items are lined up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    /// One above the other.
    Centre,
    Right,
    Top,
    /// Side by side.
    Middle,
    Bottom,
}

/// The board after a command.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub board: Board,
    /// What the command touched. Empty when all it was asked for was so already or locked.
    pub change: Change,
    /// Items it left alone because they are locked.
    pub locked: Vec<Item>,
}

/// Why a command cannot be carried out.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The board has no such item, so the selection is of an older board.
    NoItem(Item),
    NoLayer(Arc<str>),
    NoNet(NetId),
    /// Anything else, in a sentence for the user.
    Unfit(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoItem(item) => write!(f, "The board has no {item:?}."),
            Self::NoLayer(name) => write!(f, "The board has no layer {name}."),
            Self::NoNet(net) => write!(f, "The board has no net number {}.", net.0),
            Self::Unfit(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

/// KiCad keeps places in 32 bits, a little short of the full range.
const FARTHEST: Nm = i32::MAX as Nm - 10;

impl Command {
    /// The board as it would be after this command. The board itself stays as it is, so this is also the
    /// preview of a drag, made anew from the same board for every frame.
    pub fn on(&self, board: &Board) -> Result<Outcome, Error> {
        let mut draft = Draft::new(board);
        let mut locked = Vec::new();
        let mut units = |items: &[Item]| -> Result<Vec<Vec<Item>>, Error> {
            let units = Units::of(board, items)?;
            locked = units.locked.concat();
            Ok(units.free)
        };
        match self {
            Self::Move { items, by } => {
                check_place(*by)?;
                for unit in units(items)? {
                    draft.carry(&unit, Motion::Shift(*by));
                }
            }
            Self::Rotate { items, angle, about } => {
                check_angle(*angle)?;
                turn(&mut draft, &units(items)?, *about, |about| Motion::Turn {
                    about,
                    angle: *angle,
                })?;
            }
            Self::TurnOver { items, about } => turn(&mut draft, &units(items)?, *about, Motion::Over)?,
            Self::Delete { items } => {
                let gone = units(items)?.concat();
                if gone.iter().any(|i| matches!(i, Item::Property(..))) {
                    return Err(Error::Unfit("A text that belongs to a part cannot be deleted alone."));
                }
                draft.remove(gone);
            }
            Self::Duplicate { items, by } => Clipboard::copy(board, items)?.paste(&mut draft, *by)?,
            Self::Paste { clipboard, by } => clipboard.paste(&mut draft, *by)?,
            Self::Lock { items, locked } => {
                let units = Units::of(board, items)?;
                for item in units.free.into_iter().chain(units.locked).flatten() {
                    draft.lock(item, *locked);
                }
            }
            Self::Align { items, to } => {
                let units = Units::of(board, items)?;
                arrange::align(&mut draft, &units, *to)?;
                locked = units.locked.concat();
            }
            Self::Space { items, along } => arrange::space(&mut draft, units(items)?, *along)?,
            Self::Set { items, to } => setting::set(&mut draft, &units(items)?, to)?,
            Self::Add(new) => add::add(&mut draft, new)?,
            Self::Route { remove, add } => {
                draft.remove(units(remove)?.concat());
                add::add(&mut draft, add)?;
            }
            Self::Update(to) => update::update(&mut draft, to)?,
        }
        let outcome = draft.finish(board, locked);
        let after = outcome.change.after;
        if !after.is_empty() {
            check_place(after.min)?;
            check_place(after.max)?;
        }
        Ok(outcome)
    }

    /// What to call it, as in "Undo move".
    pub fn name(&self) -> &'static str {
        match self {
            Self::Move { .. } => "Move",
            Self::Rotate { .. } => "Rotate",
            Self::TurnOver { .. } => "Turn over",
            Self::Delete { .. } => "Delete",
            Self::Duplicate { .. } => "Duplicate",
            Self::Paste { .. } => "Paste",
            Self::Lock { locked: true, .. } => "Lock",
            Self::Lock { .. } => "Unlock",
            Self::Align { .. } => "Align",
            Self::Space { .. } => "Space evenly",
            Self::Set { .. } => "Change properties",
            Self::Add(_) => "Add",
            Self::Route { .. } => "Route",
            Self::Update(_) => "Update from schematic",
        }
    }
}

fn check_place(p: Point) -> Result<(), Error> {
    let fits = |v: Nm| (-FARTHEST..=FARTHEST).contains(&v);
    if fits(p.x) && fits(p.y) {
        Ok(())
    } else {
        Err(Error::Unfit("That is further away than a board can reach."))
    }
}

fn check_angle(angle: f64) -> Result<(), Error> {
    if angle.is_finite() {
        Ok(())
    } else {
        Err(Error::Unfit("That is not an angle."))
    }
}

/// Moves each unit about its pivot.
fn turn(draft: &mut Draft, units: &[Vec<Item>], about: Pivot, motion: impl Fn(Point) -> Motion) -> Result<(), Error> {
    if let Pivot::Point(p) = about {
        check_place(p)?;
    }
    for unit in units {
        let pivot = match about {
            Pivot::Point(p) => p,
            Pivot::Each => anchor(&draft.board, unit),
        };
        draft.carry(unit, motion(pivot));
    }
    Ok(())
}

/// The place a unit turns about when it turns about itself.
fn anchor(board: &Board, unit: &[Item]) -> Point {
    match *unit {
        [Item::Footprint(n)] => board.footprints[n as usize].place.at,
        [Item::Via(n)] => board.vias[n as usize].at,
        [Item::Text(n)] => board.texts[n as usize].at,
        [item @ Item::Property(f, _)] => {
            let place = board.footprints[f as usize].place;
            item.property(board).map_or(place.at, |t| place.apply(t.at))
        }
        _ => {
            let r = around(unit.iter().map(|&i| body(board, i)));
            Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
        }
    }
}
