//! The state of the window: what is open, selected and on show. Each feature adds its own methods to `Workspace` in
//! its own folder; this one holds what they all share.
//!
//! - `start`: making the window
//! - `render`: putting all its parts together; `motion`: sliding to a new layout; `drawers`: panels that open and
//!   close on the way
//! - `views`: which drawings show, and the tool in hand
//! - `selection`: what is selected; `select`: selecting it
//! - `files`: opening and saving
//! - `connecting`: working out what is joined on the board
//! - `drag`: whatever is being dragged

mod connecting;
mod drag;
pub(crate) mod drawers;
mod files;
mod motion;
mod render;
mod select;
mod selection;
mod start;
#[cfg(test)]
pub(crate) mod tests;
mod views;

use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, rc::Rc, sync::Arc, time::Instant};

use ecad_canvas::Canvas;
use gpui::{Entity, FocusHandle, KeyBinding, ScrollHandle, Subscription, Task};
use gpui_base::input::{InputState, TextareaState};

use crate::{
    acting::{Acting, Report},
    assembly::Assembly,
    autoplacing::Autoplacing,
    autorouting::Autorouting,
    board_setup::{ClassesPage, LimitsPage, SetupPage, SignalsPage, StackPage, TestingPage},
    board_update::BoardUpdate,
    bom::Bom,
    checks::Checks,
    colouring::Coloured,
    copper_jobs::CopperJobs,
    design::{Design, connections::Connections},
    design_rules::DesignRules,
    drafting::Drafting,
    drawings::SoloLayer,
    drawings::{
        board::{BoardDraw, SharedBoardOnCard},
        board_3d::Board3d,
        pointer::Pointer,
        schematic::SheetDraw,
        shows::BoardShows,
    },
    editing::{Editing, Entered},
    export::Export,
    fanout::Fanning,
    footprint_editor::FootprintEditing,
    keys::{Keys, press::HeldKeys},
    layout::{Frame, Panel, Rect},
    net_rules::NetRulesPanel,
    outlines::Outlines,
    overlays::Overlay,
    panels::{browse::Browser, tables::TablesPanel},
    part_names::PartNames,
    parts::PartBrowser,
    refilling::Refilling,
    releases::{Nightlies, Release},
    routing::Routing,
    settings::{Settings, Unit, keep::SettingsFile},
    settings_window::{SettingsPage, ShortcutCapture},
    sheet_shapes::SheetShapes,
    sheet_tools::SheetTools,
    shell::messages::Toast,
    simulate::{ResultKind, Simulation},
    start::Start,
    symbol_editor::SymbolEditing,
    theme::Theme,
    title_block::TitleBlock,
    workspace::motion::Sliding,
};

pub(crate) use drag::Drag;
pub(crate) use select::everywhere;
pub(crate) use selection::{Selection, drawn, editable};
pub(crate) use views::View;

/// The state of the window.
pub(crate) struct Workspace {
    pub design: Arc<Design>,
    /// Goes up with every design opened, so anything worked out from the last one is dropped.
    pub edition: u32,
    /// What is joined on the board. `None` until that is known, and without a board.
    pub connections: Option<Arc<Connections>>,
    /// Works that out. It stops when another design is opened.
    connecting: Option<Task<()>>,
    /// What the checks have found, and those that are running.
    pub checks: Checks,
    /// The board has changed since that was begun.
    connect_again: bool,
    /// Goes up when the connections have caught up with the board.
    pub connected: u64,
    pub editing: Editing,
    pub drafting: Drafting,
    pub sheet_tools: SheetTools,
    /// The bar that finds and replaces texts on the schematic.
    pub find_text: crate::find_text::FindText,
    /// Draws copper areas, rule areas and the board's outline, and changes their corners.
    pub outlines: Outlines,
    /// Keeps the copper of areas up to date.
    pub refilling: Refilling,
    /// Lays tracks and vias, and drags them.
    pub routing: Routing,
    /// Teardrops, stitching, shielding and tidying.
    pub copper_jobs: CopperJobs,
    /// Fans out a part.
    pub fanning: Fanning,
    /// The action that is running.
    pub acting: Option<Acting>,
    pub autoplacing: Autoplacing,
    pub silkscreen: crate::silkscreen::Silkscreen,
    /// The places the last one asks to be looked at.
    pub report: Option<Report>,
    pub autorouting: Autorouting,
    pub board_update: BoardUpdate,
    /// What the circuit needs of its layout.
    pub layout_needs: crate::layout_needs::LayoutNeeds,
    /// The comparison with an earlier version.
    pub compare: crate::compare::Compare,
    /// The versions of the project that git keeps.
    pub versions: crate::versions::Versions,
    /// The conversation with the assistant.
    pub assistant: crate::assistant::Assistant,
    /// The datasheets of the parts, for the user.
    pub datasheets: crate::datasheets::Datasheets,
    /// What it proposes to change, until the user has decided.
    pub proposals: crate::proposals::Proposals,
    /// The DXF drawing to import, and how.
    pub dxf: crate::dxf_import::DxfImport,
    pub export: Export,
    pub title_block: TitleBlock,
    pub sheet_shapes: SheetShapes,
    pub blocks: crate::blocks::Blocks,
    pub parts: PartBrowser,
    /// The windows that make a footprint or a symbol.
    pub making: crate::making::Maker,
    /// The footprint editor, and the footprint open in it.
    pub footprint: FootprintEditing,
    /// The symbol editor, and the symbol open in it.
    pub symbol: SymbolEditing,
    pub bom: Bom,
    /// The board that is being built by hand, if one is.
    pub assembly: Option<Assembly>,
    pub file: Option<PathBuf>,
    /// A net or part to select when the design being opened is ready.
    pub select_when_open: Option<String>,
    /// Commands to run then.
    pub run_when_open: Vec<&'static str>,

    pub settings: Settings,
    pub settings_file: SettingsFile,
    pub theme: Theme,
    /// Whether a newer release of the program is out.
    pub release: Release,
    pub nightlies: Nightlies,
    pub start: Start,

    pub view: View,
    pub split_in_3d: bool,
    pub tool: &'static str,
    pub selection: Selection,
    pub selected_at: Instant,
    pub result_kind: ResultKind,
    pub simulation: Simulation,
    /// Circuit simulation of the schematic.
    pub circuit: crate::circuit::Circuit,

    pub board_canvas: Entity<Canvas<BoardDraw>>,
    pub board_shows: BoardShows,
    pub board_3d: Board3d,
    pub on_card: SharedBoardOnCard,
    /// Lights up what is selected a little later, so that the light can spread.
    pub lighting: Option<Task<()>>,
    pub sheet_canvas: Entity<Canvas<SheetDraw>>,
    pub sheet: usize,
    /// The schematic was the last drawing clicked in, so its keys come first.
    pub on_sheet: bool,
    /// The last key was Tab, so whoever uses the keyboard to get about wants to see where it is.
    pub by_tab: bool,
    pub pointer: Pointer,
    pub drag: Option<Drag>,

    pub frame: Frame,
    /// Where the buttons at the edges were last drawn, each with the panel it opens.
    pub strip_places: Rc<RefCell<Vec<(Panel, Rect)>>>,
    pub sliding: Sliding,

    pub browser: Browser,
    pub part_names: PartNames,
    pub solo: Option<SoloLayer>,
    pub all_pins: bool,
    /// What a colour is being chosen for.
    pub colouring: Option<Coloured>,
    /// What was last found in the rule areas of what is selected.
    pub kept_clear: Option<crate::panels::properties::Kept>,
    pub setup_page: SetupPage,
    pub settings_page: SettingsPage,
    /// The window of settings shows a page of the board, and not one of the program.
    pub on_board_page: bool,
    /// The setting under the pointer, which its drawing marks.
    pub pointed_setting: Option<&'static str>,
    pub stack_page: StackPage,
    pub classes_page: ClassesPage,
    pub limits_page: LimitsPage,
    pub net_rules: NetRulesPanel,
    pub design_rules: DesignRules,
    pub signals_page: SignalsPage,
    pub testing_page: TestingPage,
    pub tables: TablesPanel,
    pub scrolls: BTreeMap<&'static str, ScrollHandle>,

    pub keys: Keys,
    pub(crate) base_keys: Vec<KeyBinding>,
    /// The command being given new keys, and those pressed so far.
    pub capture: Option<ShortcutCapture>,
    pub held: Option<HeldKeys>,
    /// Opens the button of the toolbar that is held down, once it was for long enough.
    pub(crate) tool_hold: Option<Task<()>>,

    pub overlay: Option<Overlay>,
    pub toast: Option<Toast>,

    pub inputs: Inputs,
    /// The box that has just changed the design, until something else is typed in it.
    pub entered: Option<Entered>,
    pub focus: FocusHandle,
    pub panes_focus: [FocusHandle; 2],
    pub tables_focus: FocusHandle,
    /// The Assistant panel, while it has no box to type in.
    pub assistant_focus: FocusHandle,

    /// Draws the menu bar in the window, as on Windows and Linux.
    pub own_menus: bool,
    /// What was ticked and could be used when the system was last given the menus, and what they were called.
    pub(crate) menu_stamp: (Vec<bool>, String),
    /// The title the system has, and whether it knows of changes that are not saved.
    title: (String, bool),
    /// Called once each frame has been laid out, by the measuring run.
    pub probe: Option<Rc<dyn Fn(Instant)>>,
    _subscriptions: Vec<Subscription>,
}

/// The boxes the user types in.
pub(crate) struct Inputs {
    pub browse: Entity<InputState>,
    pub tables: Entity<InputState>,
    pub palette: Entity<InputState>,
    pub keys: Entity<InputState>,
    /// What to look for in the Settings window.
    pub settings: Entity<InputState>,
    pub layout: Entity<InputState>,
    pub view: Entity<InputState>,
    pub parts: Entity<InputState>,
    pub part_footprint: Entity<InputState>,
    pub preset: Entity<InputState>,
    pub output_set: Entity<InputState>,
    pub version: Entity<InputState>,
    pub block_name: Entity<InputState>,
    pub block_about: Entity<InputState>,
    pub block_find: Entity<InputState>,
    /// What to look for in the schematic, and what to put in its place.
    pub find: Entity<InputState>,
    pub replace: Entity<InputState>,
    /// The question to the assistant.
    pub ask: Entity<TextareaState>,
    /// What to look for in a datasheet.
    pub document: Entity<InputState>,
}

impl Workspace {
    pub(crate) fn scroll(&mut self, id: &'static str) -> ScrollHandle {
        self.scrolls.entry(id).or_default().clone()
    }

    pub(crate) fn unit(&self) -> Unit {
        self.settings.unit
    }

    pub(crate) fn row_height(&self) -> f32 {
        if self.settings.layout.compact { 22. } else { 25. }
    }

    pub(crate) fn corner_radius(&self) -> f32 {
        if self.settings.layout.compact { 8. } else { 10. }
    }
}
