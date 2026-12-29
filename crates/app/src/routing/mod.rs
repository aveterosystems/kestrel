//! Laying tracks and vias by hand, and dragging those that are there.
//!
//! Which way a track goes and what the rules allow is up to `ecad_route`. This asks it, and shows what it says.
//!
//! - `ready`: the board as the router wants it, made away from the interface
//! - `start`: starting a track; `way`: following the pointer, clicks and going back; `end`: putting it on the board
//! - `layers`: another layer while a track or pair is on its way, through a via at the head
//! - `pair`: both tracks of a differential pair at once; `bus`: several nets side by side; `tune`: bends that make a track or a pair longer
//! - `vias`: placing one alone; `test_points`: placing test points; `drag`: dragging what is there; `by_itself`: finishing a track without the pointer
//! - `choices`: what is chosen for tracks; `choosers`: where that is shown and changed
//! - `commands`: the commands of the tools, and their keys
//! - `follow`: the tracks of parts that are carried, which stay joined to them
//! - `kept`: what everything on the layer asks for; `shading`: that on the board; `hold`: what holds the track
//! - `picture`: what is drawn; `readout`, `tune_note`: the note at the pointer; `heads_up`: the display in the corner; `gauge`: the length in it, against its rule; `words`: what is in the way, in words
//! - `properties`: the panel; `size_boxes`: the sizes and layers in it; `chosen`: those chosen for what is laid next

mod bus;
mod by_itself;
mod choices;
pub(crate) mod choosers;
mod chosen;
mod commands;
pub(crate) mod drag;
mod end;
pub(crate) mod follow;
mod gauge;
mod heads_up;
mod hold;
mod kept;
mod layers;
mod pair;
mod picture;
mod properties;
mod readout;
mod ready;
mod shading;
mod size_boxes;
mod start;
mod test_points;
mod tune;
mod tune_note;
mod vias;
mod way;
mod words;

use std::sync::Arc;

use ecad_edit::Outcome;
use ecad_model::{LayerId, NetId};
use ecad_render::Laying;
use ecad_route::{BusEnd, NoTestPoint, NoVia, PlacedTestPoint, PlacedVia, World};
use gpui::{AppContext, Context, Task};

use crate::{drawings::DrawingId, workspace::Workspace};
use bus::BusTrack;
use by_itself::Search;
pub(crate) use choices::{CORNERS, MODES, RoutingChoices, STYLES, THROUGH, TUNED, after, name};
use chosen::Chosen;
use drag::Dragging;
use follow::Following;
use kept::KeptClear;
pub(crate) use layers::PIXELS_FOR_A_LAYER;
use pair::PairTrack;
pub(crate) use picture::drawn;
use ready::Wish;
pub(crate) use shading::{CLEARANCES, ClearanceShown};
use tune::Tuning;
use way::Track;

/// The tools that lay copper, and what they are doing.
#[derive(Default)]
pub(crate) struct Routing {
    /// The board as the router wants it, and the revision that it is of.
    world: Option<(u64, Arc<World>)>,
    making: Option<Task<()>>,
    /// The state of the board that could not be made ready.
    fault: Option<u64>,
    /// What was asked for while that was being made.
    wish: Option<Wish>,
    now: Option<UnderWay>,
    /// The pads that several nets are to start from together.
    picked: Vec<BusEnd>,
    /// Those of the parts that are carried.
    following: Option<Following>,
    /// Where the next click would put a via, or why it would not.
    via: Option<Result<PlacedVia, NoVia>>,
    /// The same of a test point.
    test_point: Option<Result<PlacedTestPoint, NoTestPoint>>,
    /// What was laid last. It is drawn until the drawing of the board has this version.
    landed: Option<(u64, Arc<Laying>)>,
    /// A net to say how much is left of, once that is known.
    tell: Option<NetId>,
    chosen: Chosen,
    kept: KeptClear,
    /// How far the wheel has turned towards the next layer, as a trackpad turns it a little at a time.
    wheel: f32,
}

/// What is not on the board yet.
enum UnderWay {
    Track(Box<Track>),
    Search(Search),
    Drag(Box<Dragging>),
    Pair(Box<PairTrack>),
    Bus(Box<BusTrack>),
    Tune(Box<Tuning>),
}

impl Routing {
    /// Whether something is being laid or dragged, so that the board must not change under it.
    pub(crate) fn is_under_way(&self) -> bool {
        self.now.is_some()
    }

    fn track(&self) -> Option<&Track> {
        match &self.now {
            Some(UnderWay::Track(track)) => Some(track),
            _ => None,
        }
    }

    fn pair(&self) -> Option<&PairTrack> {
        match &self.now {
            Some(UnderWay::Pair(pair)) => Some(pair),
            _ => None,
        }
    }

    fn bus(&self) -> Option<&BusTrack> {
        match &self.now {
            Some(UnderWay::Bus(bus)) => Some(bus),
            _ => None,
        }
    }

    /// The nets of a pair or of several tracks on their way, which are lit together.
    pub(crate) fn nets_side_by_side(&self) -> Vec<NetId> {
        match &self.now {
            Some(UnderWay::Pair(pair)) => pair.route.nets().to_vec(),
            Some(UnderWay::Bus(bus)) => bus.route.nets().to_vec(),
            _ => vec![],
        }
    }

    /// Whether tracks follow the pointer that clicks fix one corner after the other: of one net, a pair or several.
    fn has_corners(&self) -> bool {
        self.track().is_some() || self.pair().is_some() || self.bus().is_some()
    }

    /// The layer that such tracks go on with after the next click.
    fn layer_to_come(&self) -> Option<LayerId> {
        match &self.now {
            Some(UnderWay::Track(track)) => Some(track.layer_to_come()),
            Some(UnderWay::Pair(pair)) => Some(pair.layer_to_come()),
            Some(UnderWay::Bus(bus)) => Some(bus.layer_to_come()),
            _ => None,
        }
    }

    fn tuning(&self) -> Option<&Tuning> {
        match &self.now {
            Some(UnderWay::Tune(tuning)) => Some(tuning),
            _ => None,
        }
    }

    fn dragging(&self) -> Option<&Dragging> {
        match &self.now {
            Some(UnderWay::Drag(dragging)) => Some(dragging),
            _ => None,
        }
    }

    /// The board without the tracks and vias that are dragged or pushed aside, as they are drawn where they go.
    pub(crate) fn hidden(&self) -> Option<&Outcome> {
        match &self.now {
            Some(UnderWay::Track(track)) => track.hidden.as_ref(),
            Some(UnderWay::Drag(dragging)) => dragging.hidden.as_ref(),
            Some(UnderWay::Pair(pair)) => pair.hidden.as_ref(),
            Some(UnderWay::Bus(bus)) => bus.hidden.as_ref(),
            Some(UnderWay::Tune(tuning)) => tuning.hidden.as_ref(),
            Some(UnderWay::Search(_)) | None => None,
        }
    }
}

impl Workspace {
    /// Forgets the design that was open.
    pub(crate) fn forget_routing(&mut self, cx: &mut Context<Self>) {
        self.stop_search();
        let old = std::mem::take(&mut self.routing);
        // A large board takes a while to let go of.
        cx.background_spawn(async move { drop(old.world) }).detach();
    }

    /// Whether a click on the board lays copper.
    pub(crate) fn lays_copper(&self) -> bool {
        matches!(self.tool, "route" | "via" | "testpoint" | "pair" | "multi" | "tune")
            && self.can_edit()
            && self.drawing_in_pane(1) == DrawingId::Board
    }

    /// Whether the board has to stay as it is, because something on it is on its way.
    pub(crate) fn holds_board(&self) -> bool {
        self.editing.carried.is_some() || self.routing.is_under_way()
    }
}
