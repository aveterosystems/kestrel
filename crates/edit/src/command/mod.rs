//! What can be done to a board.
//!
//! `mod` holds the commands and carries out the plain ones. `draft` keeps track of what a command touches,
//! `units` finds what belongs together and what is locked, `group` makes and breaks up groups, `arrange` aligns
//! and spaces, `setting` changes one property, `area` one of a copper area, `cover` how the hole of a via is closed and `lettering` one of a text, `add` checks and adds new items, `drawn` makes drawings and texts as KiCad sizes them, `hole` makes mounting holes,
//! `places` puts many parts where they were found a place, `update` brings parts and nets up to date, `copy` duplicates and pastes, and `foreign` makes what comes from
//! another board fit. `reshape` gives areas and drawings other corners, and `stack` changes what the board itself is
//! made of, `nets` the net classes and the colours of nets, `signal_checks` what the checks of return paths and crosstalk ask for, `test_point_checks` what those of test
//! points ask for, and `drilling` the back drills of holes and which pads are test points. `teardrops` changes
//! teardrops and what pads and vias ask of them.

mod add;
mod area;
mod arrange;
mod copy;
mod cover;
mod draft;
mod drawn;
mod drilling;
mod foreign;
mod group;
mod hole;
mod lettering;
mod nets;
mod places;
mod references;
mod reshape;
mod setting;
mod signal_checks;
mod stack;
mod teardrops;
mod test_point_checks;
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
pub use area::AreaSetting;
pub use copy::{Array, Clipboard};
pub use cover::CoverPart;
pub use drilling::is_plated_hole;
pub use hole::{HoleKind, MountingHole};
pub use lettering::{TextSetting, is_read_from_below};
pub(crate) use nets::has_same_classes;
pub use nets::{NetEdit, class_fits};
pub use places::PartPlace;
pub use setting::Setting;
pub use signal_checks::fits as signal_checks_fit;
pub use stack::{Relayered, SheetSetting, StackEdit, add_layers, is_symmetric, opposite, remove_layers, spans_in_use};
pub use teardrops::Anchor;
pub use test_point_checks::fits as test_point_checks_fit;
pub use units::movable;
pub(crate) use update::add_net;
pub use update::{PadUpdate, PartUpdate, Update};

/// The name of [`Command::Update`].
pub(crate) const UPDATE: &str = "Update from schematic";

/// What KiCad calls a group of tuned tracks.
const TUNED: &str = "Tuning Pattern";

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
    /// Parts at places of their own, each with the group it is in.
    Place(Vec<PartPlace>),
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
    /// Copies of what was copied, laid out as an array whose first copy is moved by `by` from where it was.
    PasteArray {
        clipboard: Arc<Clipboard>,
        by: Point,
        array: Array,
        /// Gives every part the next free reference.
        renumber: bool,
    },
    Lock {
        items: Vec<Item>,
        locked: bool,
    },
    /// Makes one group of things, of whole groups, or of both.
    Group {
        items: Vec<Item>,
    },
    /// Takes apart the outermost groups that are there as a whole. Those that are locked stay.
    Ungroup {
        items: Vec<Item>,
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
    /// What a new or dragged track leads to: it comes, and what it replaces goes.
    Route {
        what: Laying,
        remove: Vec<Item>,
        add: Vec<New>,
    },
    /// Tracks bent to give a net its length: they come in place of what they replace, as one group with what the
    /// tuning keeps of its own, as KiCad writes it.
    Tune {
        remove: Vec<Item>,
        add: Vec<New>,
        pattern: Arc<str>,
    },
    /// Makes parts and nets as the schematic has them, locked or not.
    Update(Arc<Update>),
    /// Changes what the board itself is made of.
    Stack(StackEdit),
    /// Changes net classes, who is in them, or the colours of nets.
    Nets(NetEdit),
    /// What the checks of return paths and crosstalk look at, and their limits.
    SignalChecks(SignalChecks),
    /// What the checks of test points ask for.
    TestPoints(TestPointChecks),
    /// What single nets ask for, as [`Rules::change_nets`](ecad_rules::Rules::change_nets) gives it.
    NetRules(ecad_rules::NetChange),
    /// Other corners for areas and drawings. An area takes a [`ShapeKind::Polygon`]. What is removed and added goes
    /// with it, such as a line split in two where a corner is added. Nothing is done when any of it is locked.
    Reshape {
        change: Vec<(Item, ShapeKind)>,
        remove: Vec<Item>,
        add: Vec<New>,
    },
    /// Other design variants, or other ways for parts to differ in them.
    Variants(Variants),
    /// What pads and vias ask of their teardrops, and the teardrops that go and come with that. Only teardrops can
    /// be removed, and they go whether locked or not, as KiCad makes them anew whenever it likes.
    Teardrops {
        set: Vec<(Anchor, Teardrop)>,
        remove: Vec<Item>,
        add: Vec<New>,
        /// Whether teardrops are added, which is what the step is called, or removed.
        adding: bool,
    },
}

/// What was done to lay tracks and vias, which is what the step is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Laying {
    Route,
    Pair,
    Via,
    DragTrack,
    DragVia,
    /// Vias of one net on a grid over an area.
    Stitch,
    /// Rows of vias either side of a track.
    Shield,
    /// What is spare of tracks and vias taken away, and what goes on in a line joined.
    Tidy,
    /// A short track and a via for each pad of a part, with the ways that carry them out from under it.
    FanOut,
    /// Tracks and vias for several nets at once.
    Nets,
}

impl Laying {
    const ALL: [Self; 10] = [
        Self::Route,
        Self::Pair,
        Self::Via,
        Self::DragTrack,
        Self::DragVia,
        Self::Stitch,
        Self::Shield,
        Self::Tidy,
        Self::FanOut,
        Self::Nets,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Route => "Route track",
            Self::Pair => "Route pair",
            Self::Via => "Place via",
            Self::DragTrack => "Drag track",
            Self::DragVia => "Drag via",
            Self::Stitch => "Stitch with vias",
            Self::Shield => "Shield with vias",
            Self::Tidy => "Tidy tracks",
            Self::FanOut => "Fan out",
            Self::Nets => "Route nets",
        }
    }

    /// Whether a step of this name is one of them, or of teardrops, which are known by what was done as well.
    pub(crate) fn is_name(name: &str) -> bool {
        Self::ALL.iter().any(|what| what.name() == name) || [true, false].iter().any(|&a| teardrops::name(a) == name)
    }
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
            let units = Units::to_move(board, items)?;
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
            Self::Place(places) => locked = places::put(&mut draft, places)?,
            Self::Delete { items } => {
                let units = Units::of(board, items)?;
                locked = units.locked.concat();
                let gone = units.free.concat();
                if gone.iter().any(|i| matches!(i, Item::Property(..))) {
                    return Err(Error::Unfit("Part text can't be deleted on its own."));
                }
                draft.remove(gone);
            }
            Self::Duplicate { items, by } => drop(Clipboard::copy(board, items)?.paste(&mut draft, *by)?),
            Self::Paste { clipboard, by } => drop(clipboard.paste(&mut draft, *by)?),
            Self::PasteArray {
                clipboard,
                by,
                array,
                renumber,
            } => clipboard.paste_array(&mut draft, *by, array, *renumber)?,
            Self::Lock { items, locked } => {
                let units = Units::each(board, items)?;
                // A whole group is locked as one, and unlocked with everything in it.
                group::lock(&mut draft, &units.groups, *locked);
                let is_grouped = |i: &Item| i.src(board).is_some_and(|n| units.in_groups.contains(&n));
                for item in units.all().concat() {
                    if !*locked || matches!(item, Item::Property(..)) || !is_grouped(&item) {
                        draft.lock(item, *locked);
                    }
                }
            }
            Self::Group { items } => group::group(&mut draft, items)?,
            Self::Ungroup { items } => locked = group::ungroup(&mut draft, items)?,
            Self::Align { items, to } => {
                let units = Units::to_move(board, items)?;
                arrange::align(&mut draft, &units, *to)?;
                locked = units.locked.concat();
            }
            Self::Space { items, along } => arrange::space(&mut draft, units(items)?, *along)?,
            Self::Set { items, to } => {
                // Whatever is in a group can have a setting of its own.
                let mut units = Units::each(board, items)?;
                if to.is_mark() {
                    units.free.append(&mut units.locked);
                }
                locked = units.locked.concat();
                setting::set(&mut draft, &units.free, to)?;
            }
            Self::Add(new) => {
                add::add(&mut draft, new)?;
            }
            Self::Route { remove, add, .. } => {
                let removed = units(remove)?.concat();
                draft.remove(removed.clone());
                add::add_in_place_of(&mut draft, add, &removed)?;
            }
            Self::Tune { remove, add, pattern } => {
                let removed = units(remove)?.concat();
                draft.remove(removed.clone());
                let members = add::add_in_place_of(&mut draft, add, &removed)?;
                let src = Some(draft.number(None));
                Arc::make_mut(&mut draft.board.groups).push(Group {
                    name: TUNED.into(),
                    members,
                    has_more: false,
                    locked: false,
                    src,
                    generated: Some(pattern.clone()),
                });
            }
            Self::Update(to) => update::update(&mut draft, to)?,
            Self::Stack(edit) => stack::change(&mut draft.board, edit)?,
            Self::Nets(edit) => nets::change(&mut draft.board, edit)?,
            Self::SignalChecks(to) => signal_checks::change(&mut draft.board, to)?,
            Self::TestPoints(to) => test_point_checks::change(&mut draft.board, to)?,
            Self::NetRules(to) => {
                draft.board.custom_rules.clone_from(&to.custom_rules);
                draft.board.net_routing = to.net_routing.clone();
            }
            Self::Reshape { change, remove, add } => locked = reshape::reshape(&mut draft, change, remove, add)?,
            Self::Variants(to) => draft.board.variants = to.clone(),
            Self::Teardrops { set, remove, add, .. } => teardrops::change(&mut draft, set, remove, add)?,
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
            Self::TurnOver { .. } => "Flip",
            Self::Place(_) => "Place",
            Self::Delete { .. } => "Delete",
            Self::Duplicate { .. } => "Duplicate",
            Self::Paste { .. } => "Paste",
            Self::PasteArray { .. } => "Paste as an array",
            Self::Lock { locked: true, .. } => "Lock",
            Self::Lock { .. } => "Unlock",
            Self::Group { .. } => "Group",
            Self::Ungroup { .. } => "Ungroup",
            Self::Align { .. } => "Align",
            Self::Space { .. } => "Space evenly",
            Self::Set { .. } => "Change properties",
            Self::Add(_) => "Add",
            Self::Route { what, .. } => what.name(),
            Self::Tune { .. } => "Tune length",
            Self::Update(_) => UPDATE,
            Self::Stack(_) => "Change layer stack",
            Self::Nets(edit) => edit.name(),
            Self::SignalChecks(_) => "Change signal checks",
            Self::TestPoints(_) => "Change test point checks",
            Self::NetRules(_) => "Change net settings",
            Self::Reshape { .. } => "Change shape",
            Self::Variants(_) => "Change variants",
            Self::Teardrops { adding, .. } => teardrops::name(*adding),
        }
    }
}

fn check_place(p: Point) -> Result<(), Error> {
    let fits = |v: Nm| (-FARTHEST..=FARTHEST).contains(&v);
    if fits(p.x) && fits(p.y) {
        Ok(())
    } else {
        Err(Error::Unfit("That's too far away."))
    }
}

fn check_angle(angle: f64) -> Result<(), Error> {
    if angle.is_finite() {
        Ok(())
    } else {
        Err(Error::Unfit("Not a valid angle."))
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
