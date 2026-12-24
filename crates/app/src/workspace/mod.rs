//! The state of the window: what is open, selected and on show. Each feature adds its own methods to `Workspace` in
//! its own folder; this one holds what they all share.
//!
//! - `start`: making the window
//! - `render`: putting all its parts together; `motion`: sliding to a new layout
//! - `views`: which drawings show, and the tool in hand
//! - `selection`: what is selected; `select`: selecting it
//! - `files`: opening and saving
//! - `drag`: whatever is being dragged

mod drag;
mod files;
mod motion;
mod render;
mod select;
mod selection;
mod start;
#[cfg(test)]
pub mod tests;
mod views;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use ecad_canvas::Canvas;
use ecad_model::Point as Spot;
use gpui::{Entity, FocusHandle, KeyBinding, Pixels, Point, ScrollHandle, Subscription, Task, UniformListScrollHandle};
use gpui_base::{input::InputState, motion::Easing};

use crate::{
    design::Design,
    drawings::{
        DrawingId, Thing,
        board::{BoardDraw, SharedBoardOnCard},
        board_3d::{Board3dDraw, Options3d},
        schematic::SheetDraw,
        shows::BoardShows,
    },
    keys::Keys,
    layout::{Frame, Panel},
    overlays::{Overlay, ShortcutCapture},
    panels::{SoloLayer, browse::BrowseList, tables::TablesPanel},
    settings::{Settings, Unit},
    shell::messages::Toast,
    simulate::{ResultKind, Simulation},
    theme::Theme,
    workspace::motion::{DrawnPlaces, Moving},
};

pub use drag::Drag;
pub use selection::Selection;
pub use views::View;

pub struct Workspace {
    pub design: Arc<Design>,
    /// Goes up with every design opened, so anything worked out from the last one is dropped.
    pub edition: u32,
    pub file: Option<PathBuf>,
    pub set: Settings,
    pub(crate) store: Option<PathBuf>,
    pub(crate) saving: Option<Task<()>>,
    pub keys: Keys,
    pub(crate) base_keys: Vec<KeyBinding>,
    pub t: Theme,

    pub view: View,
    pub three_d: bool,
    pub sim: ResultKind,
    pub simulation: Simulation,
    pub tool: &'static str,
    pub shows: BoardShows,
    pub pick: Selection,
    pub picked_at: Instant,
    pub sheet: usize,
    /// The schematic was the last drawing clicked in, so its keys come first.
    pub on_sheet: bool,

    pub board: Entity<Canvas<BoardDraw>>,
    /// The board in 3D, which shows in one pane at a time: which that is or was last, and whether it shows now.
    pub solid: Entity<Canvas<Board3dDraw>>,
    pub solid_at: usize,
    pub solid_on: bool,
    pub body: Options3d,
    pub loaded: SharedBoardOnCard,
    pub paper: Entity<Canvas<SheetDraw>>,
    /// What the pointer is over on a drawing, where on which drawing, and where in the window.
    pub hovered: Option<Thing>,
    pub pointer: Option<(DrawingId, Spot)>,
    pub pointer_at: Point<Pixels>,
    /// Where a selection being made was clicked, which its net lights up from.
    pub clicked: Option<(DrawingId, Spot)>,
    /// Where the last click was, which the status bar measures from.
    pub mark: Option<(DrawingId, Spot)>,
    /// The start of a measurement, and its end once that is placed.
    pub measure: Option<(Spot, Option<Spot>)>,
    pub lighting: Option<Task<()>>,
    /// A net or part to select when the design being opened is ready.
    pub to_select: Option<String>,

    pub list: BrowseList,
    pub rows: Vec<u32>,
    pub shut: BTreeSet<&'static str>,
    pub all_pins: bool,
    pub rule_tab: usize,
    pub dock: TablesPanel,

    pub frame: Frame,
    pub shown: DrawnPlaces,
    pub natural: BTreeMap<Panel, f32>,
    moving: Option<Moving>,
    pub(crate) next_move: Option<(u64, Easing)>,
    pub drag: Option<Drag>,

    pub over: Option<Overlay>,
    /// The command being given new keys, and those pressed so far.
    pub capture: Option<ShortcutCapture>,
    pub solo: Option<SoloLayer>,
    pub held: Option<(String, Instant)>,
    pub(crate) held_timer: Option<Task<()>>,
    pub toast: Option<Toast>,

    pub inputs: Inputs,
    pub focus: FocusHandle,
    pub panes_focus: [FocusHandle; 2],
    pub list_focus: FocusHandle,
    pub dock_focus: FocusHandle,
    pub list_scroll: UniformListScrollHandle,
    pub scrolls: BTreeMap<&'static str, ScrollHandle>,
    /// Draws the menu bar in the window, as on Windows and Linux.
    pub own_menus: bool,
    pub(crate) menu_stamp: Vec<bool>,
    title: String,
    /// Called once each frame has been laid out, by the measuring run.
    pub probe: Option<Rc<dyn Fn(Instant)>>,
    _subs: Vec<Subscription>,
}

pub struct Inputs {
    pub browse: Entity<InputState>,
    pub dock: Entity<InputState>,
    pub palette: Entity<InputState>,
    pub keys: Entity<InputState>,
    pub layout: Entity<InputState>,
    pub view: Entity<InputState>,
}

impl Workspace {
    pub fn scroll(&mut self, id: &'static str) -> ScrollHandle {
        self.scrolls.entry(id).or_default().clone()
    }

    pub fn unit(&self) -> Unit {
        self.set.unit
    }

    pub fn row_height(&self) -> f32 {
        if self.set.layout.compact { 22. } else { 25. }
    }

    pub fn corner_radius(&self) -> f32 {
        if self.set.layout.compact { 8. } else { 10. }
    }
}
