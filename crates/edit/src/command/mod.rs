//! What can be done to a board.
//!
//! `mod` holds the commands and carries out the plain ones, and `laying` names those that lay tracks. `draft` keeps track of what a command touches,
//! `dimension` puts dimensions on the board, `units` finds what belongs together and what is locked, `group` makes and breaks up groups, `arrange` aligns
//! and spaces, `setting` changes one property, `area` one of a copper area, `precedence` which area is filled first, `small_pads` how a new one joins the pads of small parts, `cover` how the hole of a via is closed and `lettering` one of a text, `add` checks and adds new items, `drawn` makes drawings and texts as KiCad sizes them, `hole` makes mounting holes, `test_point` test points,
//! `places` puts many parts where they were found a place and `names` their names, `repeat` lays parts out as others are, `update` brings parts and nets up to date, `copy` duplicates and pastes, and `foreign` makes what comes from
//! another board fit. `reshape` gives areas and drawings other corners, and `stack` changes what the board itself is
//! made of, `nets` the net classes and the colours of nets, `limits` the limits of the board and those of board makers, `check_settings` which findings are accepted and how bad each kind is, `signal_checks` what the checks of return paths and crosstalk ask for, `test_point_checks` what those of test
//! points ask for, and `drilling` the back drills of holes and which pads are test points. `origin` says where the grid and the files for making the board start. `teardrops` changes
//! teardrops and what pads and vias ask of them, and `join` how areas join pads.

mod add;
mod area;
mod arrange;
mod check_settings;
mod copy;
mod cover;
mod dimension;
mod draft;
mod drawn;
mod drilling;
mod foreign;
mod group;
mod hole;
mod join;
mod laying;
mod lettering;
mod limits;
mod markings;
mod names;
mod nets;
mod origin;
mod places;
mod precedence;
mod references;
mod repeat;
mod reshape;
mod setting;
mod signal_checks;
mod small_pads;
mod stack;
mod teardrops;
mod test_point;
mod test_point_checks;
mod units;
mod update;

use std::fmt;
use std::sync::Arc;

use ecad_model::*;

use crate::CheckEdit;
use crate::change::Change;
use crate::check_edit::name_of_accepting;
use crate::item::{Axis, Item};
use crate::motion::Motion;
use crate::page::{self, PageSetting};
use crate::repeat::{Block, Twin};
use draft::Draft;
use units::Units;

pub use add::New;
pub use area::AreaSetting;
pub use check_settings::Violation;
pub use copy::{Array, Clipboard};
pub use cover::CoverPart;
pub use dimension::number as dimension_number;
pub use drilling::is_plated_hole;
pub use hole::{HoleKind, MountingHole};
pub use laying::Laying;
pub(crate) use lettering::{LETTER_HEIGHTS, NO_SUCH_HEIGHT};
pub use lettering::{TextSetting, is_read_from_below};
pub use limits::{MAKER_LIMITS, MAKER_LIMITS_READ, MakerLimits};
pub use names::{NamePlace, name_of_part};
pub(crate) use nets::has_same_classes;
pub use nets::{NetEdit, class_fits};
pub use origin::Origin;
pub use places::PartPlace;
pub use precedence::add_area;
pub use setting::Setting;
pub use signal_checks::fits as signal_checks_fit;
pub use small_pads::join_gently;
pub use stack::{
    Insulation, Relayered, STANDARDS, SheetSetting, StackEdit, StackWish, Standard, Uses, add_layers, is_symmetric,
    layers_that_go, opposite, remove_layers, restack, spans_in_use, what_is_on,
};
pub use teardrops::Anchor;
pub use test_point::TestPoint;
pub use test_point_checks::fits as test_point_checks_fit;
pub use units::movable;
pub(crate) use update::add_net;
pub use update::{PadUpdate, PartUpdate, Update};

/// The name of [`Command::Update`].
pub(crate) const UPDATE: &str = "Update from schematic";

/// The name of [`Command::PlaceNames`].
pub(crate) const PLACE_NAMES: &str = "Place names";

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
    /// Lays each twin out as the block is, about its main part, which stays where it is.
    RepeatLayout {
        block: Arc<Block>,
        twins: Vec<Twin>,
    },
    /// The names of parts at places of their own. The parts stay, and may be locked.
    PlaceNames(Vec<NamePlace>),
    /// Hides the names of parts, locked or not.
    HideNames(Vec<u32>),
    /// Shows them again.
    ShowNames(Vec<u32>),
    /// Other markings: texts by their numbers that go, locked or not, and new ones with their uuids, which are marked
    /// with [`ecad_model::MARKING_TAG`].
    Mark {
        remove: Vec<u32>,
        add: Vec<(Text, u128)>,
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
    /// A dimension, in place of the one that `of` is part of or as a new one. Its text says and stands as `to` has it.
    Dimension {
        of: Option<Item>,
        to: Box<Dimension>,
    },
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
    /// The limits of the whole board. Those of solder mask and paste stay as they are.
    Limits(Box<Limits>),
    /// What the checks of return paths and crosstalk look at, and their limits.
    SignalChecks(SignalChecks),
    /// What the checks of test points ask for.
    TestPoints(TestPointChecks),
    /// Accepts findings.
    Accept(Vec<Violation>),
    /// Which findings are accepted, and how bad each kind is.
    Checks(CheckEdit),
    /// What documents and the user say of the needs of the layout, as [`Board::layout_needs`] has it.
    LayoutNeeds(Option<Arc<str>>),
    /// What feeds the nets, what parts take and the heat they give off, as [`Board::loads`] has it.
    Loads(Option<Arc<str>>),
    /// What single nets ask for, as [`Rules::change_nets`](ecad_rules::Rules::change_nets) gives it.
    NetRules(ecad_rules::NetChange),
    /// Other corners for areas and drawings. An area takes a [`ShapeKind::Polygon`]. What is removed and added goes
    /// with it, such as a line split in two where a corner is added. Nothing is done when any of it is locked.
    Reshape {
        change: Vec<(Item, ShapeKind)>,
        remove: Vec<Item>,
        add: Vec<New>,
    },
    /// Where something is measured from. `None` for the corner of the page.
    Origin(Origin, Option<Point>),
    /// The size of the page, or a line of its title block.
    Page(PageSetting),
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
    /// How areas join pads, given as a footprint and a pad of it. `None` for what the footprint and the area say.
    JoinPads(Vec<(u32, u32)>, Option<PadJoin>),
    /// How wide the spokes to pads are, given the same way.
    PadSpokes(Vec<(u32, u32)>, Option<Nm>),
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
                arrange::turn(&mut draft, &units(items)?, *about, |about| Motion::Turn {
                    about,
                    angle: *angle,
                })?;
            }
            Self::TurnOver { items, about } => arrange::turn(&mut draft, &units(items)?, *about, Motion::Over)?,
            Self::Place(places) => locked = places::put(&mut draft, places)?,
            Self::RepeatLayout { block, twins } => locked = repeat::repeat(&mut draft, block, twins)?,
            Self::PlaceNames(places) => locked = names::put(&mut draft, places)?,
            Self::HideNames(parts) => names::set_visible(&mut draft, parts, false)?,
            Self::ShowNames(parts) => names::set_visible(&mut draft, parts, true)?,
            Self::Mark { remove, add } => markings::change(&mut draft, remove, add)?,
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
            Self::Dimension { of, to } => locked = dimension::put(&mut draft, *of, to)?,
            Self::Route { remove, add, .. } => {
                let removed = units(remove)?.concat();
                draft.remove(removed.clone());
                add::add_in_place_of(&mut draft, add, &removed)?;
            }
            Self::Tune { remove, add, pattern } => {
                let removed = units(remove)?.concat();
                draft.remove(removed.clone());
                let members = add::add_in_place_of(&mut draft, add, &removed)?;
                group::tuned(&mut draft, members, pattern);
            }
            Self::Update(to) => update::update(&mut draft, to)?,
            Self::Stack(edit) => stack::change(&mut draft.board, edit)?,
            Self::Nets(edit) => nets::change(&mut draft.board, edit)?,
            Self::Limits(to) => limits::change(&mut draft.board, to)?,
            Self::SignalChecks(to) => signal_checks::change(&mut draft.board, to)?,
            Self::TestPoints(to) => test_point_checks::change(&mut draft.board, to)?,
            Self::Accept(found) => check_settings::accept(&mut draft, found),
            Self::Checks(edit) => check_settings::change(&mut draft, edit),
            Self::LayoutNeeds(to) => draft.board.layout_needs.clone_from(to),
            Self::Loads(to) => draft.board.loads.clone_from(to),
            Self::NetRules(to) => {
                draft.board.custom_rules.clone_from(&to.custom_rules);
                draft.board.net_routing = to.net_routing.clone();
            }
            Self::Reshape { change, remove, add } => locked = reshape::reshape(&mut draft, change, remove, add)?,
            Self::Origin(of, at) => of.set(&mut draft.board, *at)?,
            Self::Page(to) => draft.retitle(to)?,
            Self::Variants(to) => draft.board.variants = to.clone(),
            Self::Teardrops { set, remove, add, .. } => teardrops::change(&mut draft, set, remove, add)?,
            Self::JoinPads(pads, to) => join::change(&mut draft, pads, |own| own.join = *to)?,
            Self::PadSpokes(pads, to) => join::change(&mut draft, pads, |own| own.spoke_width = *to)?,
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
            Self::RepeatLayout { .. } => "Repeat layout",
            Self::PlaceNames(_) => PLACE_NAMES,
            Self::HideNames(_) => "Hide names",
            Self::ShowNames(_) => "Show names",
            Self::Mark { .. } => "Mark up board",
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
            Self::Dimension { of: None, .. } => "Add dimension",
            Self::Dimension { .. } => "Change dimension",
            Self::Route { what, .. } => what.name(),
            Self::Tune { .. } => "Tune length",
            Self::Update(_) => UPDATE,
            Self::Stack(_) => "Change layer stack",
            Self::Nets(edit) => edit.name(),
            Self::Limits(_) => "Change board limits",
            Self::SignalChecks(_) => "Change signal checks",
            Self::TestPoints(_) => "Change test point checks",
            Self::Accept(found) => name_of_accepting(found.len()),
            Self::Checks(edit) => edit.name(),
            Self::LayoutNeeds(_) => "Change layout needs",
            Self::Loads(_) => "Change loads",
            Self::NetRules(_) => "Change design rules",
            Self::Reshape { .. } => "Change shape",
            Self::Origin(of, at) => of.step_name(at.is_some()),
            Self::Page(_) => page::NAME,
            Self::Variants(_) => "Change variants",
            Self::Teardrops { adding, .. } => teardrops::name(*adding),
            Self::JoinPads(..) | Self::PadSpokes(..) => "Change pad connections",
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
