//! The window: what is open, selected and on show, and the one place every command is run.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use ecad_canvas::Canvas;
use ecad_model::{LayerId, NetId, Point as Spot, Side as BoardSide};
use ecad_nets::Item as Drawn;
use gpui::{
    Action, App, AppContext, ClipboardItem, Context, CursorStyle, Entity, ExternalPaths, FocusHandle, Focusable,
    FontFeatures, HitboxBehavior, IntoElement, KeyBinding, KeystrokeEvent, Menu, MenuItem, MouseButton, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathPromptOptions, Pixels, Point, Render, Role, ScrollHandle, ScrollStrategy,
    SharedString, Styled, Subscription, Task, UniformListScrollHandle, Window, canvas, div, prelude::*, px,
};
use gpui_base::{
    input::{InputAccessibility, InputEvent, InputState},
    motion::Easing,
};
use serde::{Deserialize, Serialize};

use crate::{
    board::{self, BoardDraw, OnCard},
    commands::{COMMANDS, Command, MENUS, Place, index, menu_items},
    design::{Design, footprint_name, open_design},
    dock::DockView,
    drawing::{Eye, On, Thing},
    keys::{Changed, Keys, Press, chord, show},
    layout::{BUILT_IN, Dock, Drop, Frame, Gap, Layout, Move, Panel, Panes, Rect, Side, built_in},
    overlays::{Capture, Kind, Over, Pop, What},
    panels::Solo,
    settings::{self, BoardView, Settings, Unit},
    sheet::{self, SheetDraw},
    sim::Simulation,
    solid::{self, Body, SolidDraw},
    theme::{Mode, Theme},
    widgets::{EASE, Pressed, SWAP, ms, progress},
};

/// Runs a command by name. Menus and shortcuts both send this.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = app, no_json)]
pub struct Run {
    pub id: &'static str,
}

/// Stands in for a command that cannot be used now. The Mac menu bar greys out what nothing
/// answers, and only that.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = app, no_json)]
struct Unready {
    id: &'static str,
}

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = app, no_json)]
pub struct OpenRecent {
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Schematic,
    Split,
    Board,
    Simulate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sim {
    Drop,
    Current,
    Heat,
    Signals,
}

/// What happens to the layers other than the one being worked on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Others {
    Show,
    Dim,
    Hide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Nets,
    Parts,
    Sheets,
}

/// What is selected, by position in the design. Lists are never empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Pick {
    #[default]
    Nothing,
    Net(NetId),
    Tracks(Vec<usize>),
    Vias(Vec<usize>),
    Parts(Vec<usize>),
    /// Things on the schematic that are neither a part nor a net of the design, such as a child sheet or a bus. Each
    /// goes with the use of its sheet.
    Drawn(Vec<(u32, Drawn)>),
}

impl Pick {
    pub fn len(&self) -> usize {
        match self {
            Self::Nothing => 0,
            Self::Net(_) => 1,
            Self::Tracks(l) | Self::Vias(l) | Self::Parts(l) => l.len(),
            Self::Drawn(l) => l.len(),
        }
    }

    /// Both together, or the first without the second. `None` when they are different kinds of thing.
    fn with(&self, other: &Self, without: bool) -> Option<Self> {
        fn mix<T: Copy + Eq + std::hash::Hash>(a: &[T], b: &[T], without: bool) -> Vec<T> {
            let (old, new): (HashSet<_>, HashSet<_>) = (a.iter().collect(), b.iter().collect());
            let kept = a.iter().filter(|i| !without || !new.contains(i));
            let added = b.iter().filter(|i| !without && !old.contains(i));
            kept.chain(added).copied().collect()
        }
        let all = match (self, other) {
            (Self::Parts(a), Self::Parts(b)) => Self::Parts(mix(a, b, without)),
            (Self::Tracks(a), Self::Tracks(b)) => Self::Tracks(mix(a, b, without)),
            (Self::Vias(a), Self::Vias(b)) => Self::Vias(mix(a, b, without)),
            (Self::Drawn(a), Self::Drawn(b)) => Self::Drawn(mix(a, b, without)),
            _ => return None,
        };
        Some(if all.len() == 0 { Self::Nothing } else { all })
    }

    pub fn holds(&self, some: &Self) -> bool {
        self.with(some, false)
            .map_or(self == some, |all| all.len() == self.len())
    }

    /// Everything in both, or only the second when they are different kinds of thing.
    pub fn merged(&self, new: Self) -> Self {
        self.with(&new, false).unwrap_or(new)
    }

    /// The first without the second if it was in there, and with it if not.
    pub fn joined(&self, new: Self) -> Self {
        if self.holds(&new) {
            self.with(&new, true).unwrap_or_default()
        } else {
            self.merged(new)
        }
    }
}

/// Things the board can show besides copper, with whether each starts on.
pub const SHOWS: [(&str, &str, bool); 8] = [
    ("silk", "Silkscreen", true),
    ("refs", "Part names", true),
    ("names", "Net names on copper", true),
    ("courtyard", "Courtyards", false),
    ("fab", "Part outlines", false),
    ("mask", "Mask openings", false),
    ("paste", "Paste stencil", false),
    ("marks", "Errors", true),
];
pub const FILTERS: [&str; 5] = ["Parts", "Pads", "Tracks", "Vias", "Copper areas"];
pub const STRENGTHS: [&str; 5] = ["Tracks", "Pads", "Vias", "Areas", "Dimmed"];
pub const GRIDS: [f32; 6] = [0.025, 0.05, 0.1, 0.25, 0.5, 1.27];

/// What the drawings are asked to show. The canvas reads this and nothing else of ours.
#[derive(Clone, Debug)]
pub struct Shows {
    /// The copper layer being worked on, and which can be seen, counted from the top.
    pub layer: usize,
    pub seen: Vec<bool>,
    pub others: Others,
    pub extras: BTreeSet<&'static str>,
    /// How strongly tracks, pads, vias, areas and dimmed layers are drawn, from 0 to 1.
    pub strength: [f32; 5],
    pub filter: [bool; 5],
    pub flipped: bool,
    pub grid: f32,
}

impl Shows {
    fn new(d: &Design) -> Self {
        Self {
            layer: 0,
            seen: vec![true; d.facts.copper.len()],
            others: Others::Dim,
            extras: SHOWS.iter().filter(|s| s.2).map(|s| s.0).collect(),
            strength: [1., 1., 1., 1., 0.26],
            filter: [true; 5],
            flipped: false,
            grid: 0.1,
        }
    }

    pub fn save(&self) -> BoardView {
        BoardView {
            layer: self.layer,
            seen: self.seen.clone(),
            others: self.others,
            extras: self.extras.iter().map(|e| (*e).to_owned()).collect(),
            strength: self.strength,
            flipped: self.flipped,
        }
    }

    /// Goes back to a saved view, which may be of a board with more or fewer layers.
    pub fn load(&mut self, v: &BoardView) {
        let count = self.seen.len();
        self.seen = (0..count).map(|i| v.seen.get(i).copied().unwrap_or(true)).collect();
        self.layer = v.layer.min(count.saturating_sub(1));
        if let Some(on) = self.seen.get_mut(self.layer) {
            *on = true;
        }
        self.others = v.others;
        self.extras = SHOWS
            .iter()
            .map(|s| s.0)
            .filter(|id| v.extras.iter().any(|e| e == id))
            .collect();
        self.strength = v.strength.map(|s| if s.is_finite() { s.clamp(0., 1.) } else { 1. });
        self.flipped = v.flipped;
    }
}

/// Everything that slides when the layout changes, where it was last drawn.
#[derive(Clone, Default)]
pub struct Shown {
    pub panels: Vec<(Panel, Vec<Panel>, Rect)>,
    pub bar: Rect,
    pub panes: [Rect; 2],
}

struct Moving {
    from: Shown,
    at: Instant,
    time: u64,
    ease: Easing,
}

pub enum Drag {
    Gap {
        gap: Gap,
        from: Point<Pixels>,
        layout: Box<Layout>,
        frame: Box<Frame>,
    },
    Panel {
        panel: Panel,
        from: Point<Pixels>,
        at: Option<Point<Pixels>>,
        drop: Option<Drop>,
    },
    /// A drawing carried by its name, to swap the two over.
    Pane {
        second: bool,
        from: Point<Pixels>,
        at: Option<Point<Pixels>>,
    },
    /// A press on a drawing, with whether it adds to the selection or means the net and not the part.
    Drawing {
        on: On,
        button: MouseButton,
        from: Point<Pixels>,
        last: Point<Pixels>,
        moved: bool,
        add: bool,
        net: bool,
    },
}

impl Drag {
    fn button(&self) -> MouseButton {
        match self {
            Self::Drawing { button, .. } => *button,
            _ => MouseButton::Left,
        }
    }
}

pub struct Toast {
    pub text: SharedString,
    pub at: Instant,
    pub gone: Option<Instant>,
    _timer: Task<()>,
}

pub struct Inputs {
    pub browse: Entity<InputState>,
    pub dock: Entity<InputState>,
    pub palette: Entity<InputState>,
    pub keys: Entity<InputState>,
    pub layout: Entity<InputState>,
    pub view: Entity<InputState>,
}

pub struct Workspace {
    pub design: Arc<Design>,
    /// Goes up with every design opened, so anything worked out from the last one is dropped.
    pub edition: u32,
    pub file: Option<PathBuf>,
    pub set: Settings,
    store: Option<PathBuf>,
    saving: Option<Task<()>>,
    pub keys: Keys,
    base_keys: Vec<KeyBinding>,
    pub t: Theme,

    pub view: View,
    pub three_d: bool,
    pub sim: Sim,
    pub simulation: Simulation,
    pub tool: &'static str,
    pub shows: Shows,
    pub pick: Pick,
    pub picked_at: Instant,
    pub sheet: usize,
    /// The schematic was the last drawing clicked in, so its keys come first.
    pub on_sheet: bool,

    pub board: Entity<Canvas<BoardDraw>>,
    /// The board in 3D, which shows in one pane at a time: which that is or was last, and whether it shows now.
    pub solid: Entity<Canvas<SolidDraw>>,
    pub solid_at: usize,
    pub solid_on: bool,
    pub body: Body,
    pub loaded: OnCard,
    pub paper: Entity<Canvas<SheetDraw>>,
    /// What the pointer is over on a drawing, where on which drawing, and where in the window.
    pub hovered: Option<Thing>,
    pub pointer: Option<(On, Spot)>,
    pub pointer_at: Point<Pixels>,
    /// Where a selection being made was clicked, which its net lights up from.
    pub clicked: Option<(On, Spot)>,
    /// Where the last click was, which the status bar measures from.
    pub mark: Option<(On, Spot)>,
    /// The start of a measurement, and its end once that is placed.
    pub measure: Option<(Spot, Option<Spot>)>,
    pub lighting: Option<Task<()>>,
    /// A net or part to select when the design being opened is ready.
    pub to_select: Option<String>,

    pub list: List,
    pub rows: Vec<u32>,
    pub shut: BTreeSet<&'static str>,
    pub all_pins: bool,
    pub rule_tab: usize,
    pub dock: DockView,

    pub frame: Frame,
    pub shown: Shown,
    pub natural: BTreeMap<Panel, f32>,
    moving: Option<Moving>,
    next_move: Option<(u64, Easing)>,
    pub drag: Option<Drag>,

    pub over: Option<Over>,
    /// The command being given new keys, and those pressed so far.
    pub capture: Option<Capture>,
    pub solo: Option<Solo>,
    pub held: Option<(String, Instant)>,
    held_timer: Option<Task<()>>,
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
    menu_stamp: Vec<bool>,
    title: String,
    /// Called once each frame has been laid out, by the measuring run.
    pub probe: Option<Rc<dyn Fn(Instant)>>,
    _subs: Vec<Subscription>,
}

impl Workspace {
    /// `note` is something to tell the user about the settings, such as that they were damaged.
    pub fn new(
        design: Design,
        (set, note): (Settings, Option<String>),
        own_menus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = settings::path();
        let mut input = |label: &'static str| {
            cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(label);
                s.set_accessibility(
                    InputAccessibility::new(Some(Role::TextInput))
                        .with_label(Some(label.into()))
                        .with_placeholder(Some(label.into())),
                );
                s
            })
        };
        let inputs = Inputs {
            browse: input("Filter nets"),
            dock: input("Filter"),
            palette: input("Search or run a command"),
            keys: input("Search by name or key"),
            layout: input("Name this layout"),
            view: input("Name this view"),
        };
        let weak = cx.weak_entity();
        let _subs = vec![
            cx.subscribe_in(&inputs.browse, window, |this, _, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    this.fill_list(cx);
                }
            }),
            cx.subscribe_in(&inputs.dock, window, |this, input, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    let ask = input.read(cx).value().to_string();
                    this.dock_ask(ask);
                    cx.notify();
                }
            }),
            cx.subscribe_in(&inputs.palette, window, |this, _, e: &InputEvent, window, cx| match e {
                InputEvent::Change => this.find(cx),
                InputEvent::PressEnter { .. } => this.palette_go(None, window, cx),
                _ => {}
            }),
            cx.subscribe_in(&inputs.keys, window, |_, _, _: &InputEvent, _, cx| cx.notify()),
            cx.subscribe_in(&inputs.layout, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.save_layout(window, cx);
                }
            }),
            cx.subscribe_in(&inputs.view, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.save_view(window, cx);
                }
            }),
            cx.intercept_keystrokes(move |e, window, cx| {
                if weak
                    .update(cx, |this, cx| this.key(e, window, cx))
                    .is_ok_and(|used| used)
                {
                    cx.stop_propagation();
                }
            }),
            cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
            cx.observe_window_bounds(window, |this, window, cx| {
                let b = window.window_bounds().get_bounds();
                let f = f32::from;
                let now = [f(b.origin.x), f(b.origin.y), f(b.size.width), f(b.size.height)];
                if this.set.window != Some(now) {
                    this.set.window = Some(now);
                    this.keep(cx);
                }
            }),
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            cx.on_app_quit(|this, _| {
                this.save();
                // There is no window left to say so in.
                if let Err(e) = this.save_setup() {
                    eprintln!("Could not save the simulation setup: {e}");
                }
                async {}
            }),
        ];

        let loaded = OnCard::default();
        let simulation = Simulation::new(&design);
        let base_keys = cx.key_bindings().borrow().bindings().cloned().collect();
        let mut this = Self {
            shows: Shows::new(&design),
            board: board::canvas(design.scene.clone(), loaded.clone(), cx),
            solid: solid::canvas_of(&design, loaded.clone(), cx),
            solid_at: 1,
            solid_on: false,
            body: Body::default(),
            loaded,
            paper: sheet::canvas(design.sheets.first().cloned().flatten(), cx),
            hovered: None,
            pointer: None,
            pointer_at: Point::default(),
            clicked: None,
            mark: None,
            measure: None,
            lighting: None,
            to_select: None,
            design: Arc::new(design),
            edition: 0,
            file: None,
            keys: Keys::new(set.key_set, set.keys.clone()),
            base_keys,
            t: Theme::new(&set.looks),
            set,
            store,
            saving: None,
            view: View::Split,
            three_d: false,
            sim: Sim::Drop,
            simulation,
            tool: "select",
            pick: Pick::Nothing,
            picked_at: Instant::now(),
            sheet: 0,
            on_sheet: false,
            list: List::Nets,
            rows: vec![],
            shut: ["Copper by layer", "Stackup", "Library", "Rules", "Method"].into(),
            all_pins: false,
            rule_tab: 0,
            dock: DockView::default(),
            frame: Frame::default(),
            shown: Shown::default(),
            natural: BTreeMap::new(),
            moving: None,
            next_move: None,
            drag: None,
            over: None,
            capture: None,
            solo: None,
            held: None,
            held_timer: None,
            toast: None,
            inputs,
            focus: cx.focus_handle(),
            panes_focus: [cx.focus_handle(), cx.focus_handle()],
            list_focus: cx.focus_handle(),
            dock_focus: cx.focus_handle(),
            list_scroll: UniformListScrollHandle::new(),
            scrolls: BTreeMap::new(),
            own_menus,
            menu_stamp: vec![],
            title: String::new(),
            probe: None,
            _subs,
        };
        this.focus.focus(window, cx);
        this.paint_base(cx);
        this.bind(cx);
        this.fill_list(cx);
        if let Some(note) = note {
            this.flash(note, cx);
        }
        this
    }

    // ---- what is on show ----

    pub fn panes(&self) -> Panes {
        match self.view {
            View::Schematic => Panes::First,
            View::Split => Panes::Both,
            View::Board | View::Simulate => Panes::Second,
        }
    }

    pub fn signals(&self) -> bool {
        self.view == View::Simulate && self.sim == Sim::Signals
    }

    /// Whether commands go to the schematic rather than the board.
    pub fn sheet_active(&self) -> bool {
        self.view == View::Schematic || (self.view == View::Split && !self.set.layout.twin && self.on_sheet)
    }

    pub fn row(&self) -> f32 {
        if self.set.layout.compact { 22. } else { 25. }
    }

    pub fn radius(&self) -> f32 {
        if self.set.layout.compact { 8. } else { 10. }
    }

    pub fn layer_colour(&self, i: usize) -> gpui::Hsla {
        crate::theme::hex(self.set.looks.layer(i, self.design.facts.copper.len()))
    }

    pub fn colour_of(&self, l: LayerId) -> gpui::Hsla {
        self.design.copper_at(l).map_or(self.t.ink3, |i| self.layer_colour(i))
    }

    pub fn unit(&self) -> Unit {
        self.set.unit
    }

    pub fn scroll(&mut self, id: &'static str) -> ScrollHandle {
        self.scrolls.entry(id).or_default().clone()
    }

    /// The parts, tracks or vias behind the selection, if it is of that kind.
    pub fn picked_parts(&self) -> &[usize] {
        if let Pick::Parts(p) = &self.pick { p } else { &[] }
    }

    /// The net the selection is on, if it is on just one.
    pub fn picked_net(&self) -> Option<NetId> {
        let b = &self.design.board;
        let one = |mut nets: Vec<NetId>| {
            nets.dedup();
            (nets.len() == 1).then(|| nets[0])
        };
        match &self.pick {
            Pick::Net(n) => Some(*n),
            Pick::Tracks(t) => one(t.iter().filter_map(|i| Some(b.tracks.get(*i)?.net)).collect()),
            Pick::Vias(v) => one(v.iter().filter_map(|i| Some(b.vias.get(*i)?.net)).collect()),
            _ => None,
        }
    }

    /// The nets to light: the one that is selected, or those on a bus that is.
    pub fn lit(&self) -> Vec<NetId> {
        let d = &self.design;
        let net = |n: ecad_nets::Net| d.facts.net_of.get(n.0 as usize).copied();
        let nets: Vec<NetId> = match &self.pick {
            Pick::Drawn(l) => {
                let on = l.iter().filter_map(|&(at, i)| d.nets.net(at as usize, i));
                on.flat_map(|b| d.nets.members(b)).filter_map(|n| net(*n)).collect()
            }
            _ => self.picked_net().into_iter().collect(),
        };
        nets.into_iter().filter(|n| *n != NetId::NONE).collect()
    }

    // ---- settings ----

    /// Saves soon, so a drag does not write the file at every step.
    pub fn keep(&mut self, cx: &mut Context<Self>) {
        self.saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(500)).await;
            let _ = this.update(cx, |this, _| this.save());
        }));
    }

    fn save(&mut self) {
        let Some(path) = &self.store else { return };
        if let Err(e) = self.set.save(path) {
            eprintln!("Could not save the settings: {e}");
        }
    }

    pub fn restyle(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut crate::theme::Looks)) {
        f(&mut self.set.looks);
        self.t = Theme::new(&self.set.looks);
        self.paint_base(cx);
        self.keep(cx);
        cx.notify();
    }

    /// Gives the text boxes and scroll bars our colours.
    fn paint_base(&self, cx: &mut Context<Self>) {
        let t = &self.t;
        let theme = gpui_base::Theme::global_mut(cx);
        theme.appearance = if t.dark {
            gpui_base::ThemeAppearance::Dark
        } else {
            gpui_base::ThemeAppearance::Light
        };
        let c = &mut theme.tokens.colors;
        c.background = t.panel;
        c.foreground = t.ink;
        c.muted_foreground = t.ink3;
        c.border = t.line;
        c.input = t.line;
        c.primary = t.ink;
        c.accent = t.raised;
        c.ring = t.act;
        c.selection = t.act.opacity(0.32);
        let (clear, thumb) = (gpui::transparent_black(), t.ink3);
        theme.scrollbar = gpui_base::ScrollbarTheme::new().with_styles(
            gpui_base::ScrollbarStyles::default()
                .track(|s| s.bg(clear).border_color(clear))
                .track_hover(|s| s.bg(clear).border_color(clear))
                .track_active(|s| s.bg(clear).border_color(clear))
                .thumb(|s| s.bg(thumb.opacity(0.45)))
                .thumb_hover(|s| s.bg(thumb.opacity(0.7)))
                .thumb_active(|s| s.bg(thumb.opacity(0.8))),
        );
    }

    pub fn bind(&mut self, cx: &mut Context<Self>) {
        cx.clear_key_bindings();
        cx.bind_keys(self.base_keys.iter().cloned());
        let ours = self.keys.native().into_iter().filter_map(|(id, stroke)| {
            // A key this system does not know is only missing from the menus.
            KeyBinding::load(&stroke, Box::new(Run { id }), None, false, None, cx).ok()
        });
        let ours: Vec<_> = ours.collect();
        cx.bind_keys(ours);
        self.menu_stamp.clear();
    }

    pub fn keys_changed(&mut self, cx: &mut Context<Self>) {
        self.set.keys = self.keys.own().clone();
        self.bind(cx);
        self.keep(cx);
        cx.notify();
    }

    // ---- messages ----

    pub fn flash(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(3200)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(t) = &mut this.toast {
                    t.gone = Some(Instant::now());
                }
                cx.notify();
            });
        });
        self.toast = Some(Toast {
            text: text.into(),
            at: Instant::now(),
            gone: None,
            _timer: timer,
        });
        cx.notify();
    }

    pub fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.flash(format!("Copied {text}."), cx);
    }

    // ---- layout ----

    /// Changes the layout and lets everything slide to its new place.
    pub fn relay(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Layout)) {
        f(&mut self.set.layout);
        self.next_move = Some((320, EASE));
        self.keep(cx);
        cx.notify();
    }

    pub fn toggle_side(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.set.layout.groups(side).is_empty() {
            self.flash("No panels there. Drag one over, or pick one from the Window menu.", cx);
            return;
        }
        self.relay(cx, |l| l.off[side as usize] = !l.off[side as usize]);
    }

    /// Keeps the toolbar and row size as they are, since those are taste and not place.
    pub fn use_layout(&mut self, to: Layout, cx: &mut Context<Self>) {
        self.relay(cx, |l| {
            let old = std::mem::replace(l, to);
            l.compact = old.compact;
            if l.hidden_tools.is_empty() {
                l.hidden_tools = old.hidden_tools;
            }
            l.tool_names |= old.tool_names;
        });
    }

    /// The name typed in a box, which is then emptied. With no name yet, the box is ready for one.
    fn name_from(input: &Entity<InputState>, window: &mut Window, cx: &mut App) -> Option<String> {
        let name = input.read(cx).value().trim().to_owned();
        input.update(cx, |i, cx| {
            if name.is_empty() {
                i.focus(window, cx);
            } else {
                i.set_value("", window, cx);
            }
        });
        (!name.is_empty()).then_some(name)
    }

    pub fn save_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = Self::name_from(&self.inputs.layout, window, cx) {
            self.set.layouts.insert(name.clone(), self.set.layout.clone());
            self.keep(cx);
            self.flash(format!("Saved the layout {name}."), cx);
        }
    }

    pub fn save_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = Self::name_from(&self.inputs.view, window, cx) {
            self.set.views.insert(name.clone(), self.shows.save());
            self.keep(cx);
            self.flash(format!("Saved the view {name}."), cx);
        }
    }

    pub fn show_dock(&mut self, dock: Dock, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.set.layout.is_seen(Panel::Tables);
        let asked = self.dock.ask(dock);
        self.inputs.dock.update(cx, |i, cx| i.set_value(asked, window, cx));
        if was {
            self.set.layout.dock = Some(dock);
            self.keep(cx);
        } else {
            self.relay(cx, |l| {
                l.dock = Some(dock);
                l.show(Panel::Tables, true);
            });
        }
        cx.notify();
    }

    // ---- views and tools ----

    pub fn set_view(&mut self, v: View, cx: &mut Context<Self>) {
        if v == self.view {
            return;
        }
        self.view = v;
        self.tool = "select";
        if v == View::Simulate {
            self.pick = Pick::Nothing;
            self.simulate(self.sim, cx);
        } else {
            self.sim_leave(cx);
        }
        if v == View::Schematic && self.list == List::Sheets {
            self.list = List::Nets;
            self.fill_list(cx);
        }
        self.next_move = Some((280, SWAP));
        cx.notify();
    }

    fn set_tool(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let place = index(id).map(|i| COMMANDS[i].place);
        if place == Some(Place::Schematic) && !(self.view == View::Split && !self.set.layout.twin) {
            self.set_view(View::Schematic, cx);
        }
        if place == Some(Place::Board) && matches!(self.view, View::Schematic | View::Simulate) {
            self.set_view(View::Board, cx);
        }
        self.tool = id;
        self.measure = None;
        let sheet = place == Some(Place::Schematic);
        if id != "select" {
            self.on_sheet = sheet;
            self.three_d &= sheet;
        }
        self.panes_focus[usize::from(!self.sheet_active())].focus(window, cx);
        cx.notify();
    }

    /// Puts the tool in hand away.
    pub fn set_select(&mut self, cx: &mut Context<Self>) {
        self.tool = "select";
        self.measure = None;
        cx.notify();
    }

    pub fn step_layer(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.shows.seen.len();
        if n == 0 {
            return;
        }
        let l = (self.shows.layer as isize + by).rem_euclid(n as isize) as usize;
        self.set_layer(l, cx);
        let d = &self.design;
        let note = format!(
            "{}, {}.",
            d.layer_name(d.facts.copper[l]),
            d.facts.role[l].to_lowercase()
        );
        self.flash(note, cx);
    }

    pub fn set_layer(&mut self, l: usize, cx: &mut Context<Self>) {
        self.shows.layer = l;
        if let Some(seen) = self.shows.seen.get_mut(l) {
            *seen = true;
        }
        cx.notify();
    }

    pub fn show_extra(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self.shows.extras.remove(id) {
            self.shows.extras.insert(id);
        }
        cx.notify();
    }

    // ---- selection ----

    /// Selects something. `here` is set when it was clicked in a list, which then keeps its place.
    pub fn select(&mut self, pick: Pick, here: bool, cx: &mut Context<Self>) {
        let from = self.clicked.take();
        self.mark = from.or(self.mark);
        if pick == self.pick {
            return;
        }
        let d = self.design.clone();
        self.pick = pick;
        self.picked_at = Instant::now();
        self.all_pins = false;
        self.scroll("props").set_offset(Point::default());
        let on: Vec<usize> = match (&self.pick, self.picked_net()) {
            (Pick::Parts(p), _) => d
                .board
                .footprints
                .get(p[0])
                .and_then(|f| d.facts.symbols.get(f.reference()))
                .map_or(vec![], |l| l.iter().map(|s| s.0).collect()),
            (_, Some(n)) => d.facts.sheets_of.get(&n).cloned().unwrap_or_default(),
            _ => vec![],
        };
        if let Some(first) = on.first()
            && !on.contains(&self.sheet)
        {
            self.set_sheet(*first, cx);
        }
        if !here && let Some(row) = self.list_row() {
            self.list_scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        let place = |on| from.filter(|f| f.0 == on).map(|f| f.1);
        self.show_on_board(place(On::Board), cx);
        self.show_on_sheet(place(On::Sheet), cx);
        cx.notify();
    }

    pub fn select_named(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let Some(name) = name else { return };
        let f = &self.design.facts;
        let part = |i: &&usize| self.design.board.footprints[**i].reference() == name;
        let pick = match f.part_list.iter().find(part) {
            Some(i) => Some(Pick::Parts(vec![*i])),
            None => f
                .net_list
                .iter()
                .find(|n| self.design.net_name(**n) == name)
                .map(|n| Pick::Net(*n)),
        };
        match pick {
            Some(p) => self.select(p, false, cx),
            None => self.flash(format!("There is no net or part called {name}."), cx),
        }
    }

    /// Adds a part to the selection, or takes it out.
    pub fn toggle_part(&mut self, i: usize, cx: &mut Context<Self>) {
        let mut parts = self.picked_parts().to_vec();
        match parts.iter().position(|p| *p == i) {
            Some(k) => {
                parts.remove(k);
            }
            None => parts.push(i),
        }
        let pick = if parts.is_empty() {
            Pick::Nothing
        } else {
            Pick::Parts(parts)
        };
        self.select(pick, true, cx);
    }

    fn select_similar(&mut self, cx: &mut Context<Self>) {
        let b = &self.design.board;
        let alike =
            |n: usize, same: &mut dyn FnMut(usize) -> bool| -> Vec<usize> { (0..n).filter(|i| same(*i)).collect() };
        let (pick, what) = match &self.pick {
            Pick::Parts(p) => {
                let me = &b.footprints[p[0]];
                let list = alike(b.footprints.len(), &mut |i| {
                    b.footprints[i].value() == me.value() && b.footprints[i].library == me.library
                });
                (Pick::Parts(list), "same value and footprint")
            }
            Pick::Tracks(t) => {
                let me = b.tracks[t[0]];
                let list = alike(b.tracks.len(), &mut |i| {
                    b.tracks[i].width == me.width && b.tracks[i].layer == me.layer
                });
                (Pick::Tracks(list), "same width and layer")
            }
            Pick::Vias(v) => {
                let me = b.vias[v[0]];
                (
                    Pick::Vias(alike(b.vias.len(), &mut |i| b.vias[i].size == me.size)),
                    "same size",
                )
            }
            _ => {
                self.flash("Select a part, track or via first.", cx);
                return;
            }
        };
        let n = pick.len();
        self.select(pick, false, cx);
        let note = if n > 1 {
            format!("{n} alike: {what}.")
        } else {
            "Nothing else like it.".into()
        };
        self.flash(note, cx);
    }

    // ---- files ----

    fn ask_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            let _ = this.update_in(cx, |this, _, cx| match answer {
                Ok(Some(paths)) => {
                    if let Some(p) = paths.into_iter().next() {
                        this.open(p, cx);
                    }
                }
                Ok(None) => {}
                Err(e) => this.flash(format!("Could not ask for a file: {e}"), cx),
            });
        })
        .detach();
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.flash(format!("Opening {name}."), cx);
        let read = {
            let path = path.clone();
            let failed = format!("{name} could not be opened, because of a fault in this program.");
            // A fault while reading must not take down what is already open.
            cx.background_spawn(
                async move { catch_unwind(AssertUnwindSafe(|| open_design(&path))).unwrap_or(Err(failed)) },
            )
        };
        cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |this, cx| match found {
                Ok(d) => {
                    this.set.opened(&path);
                    this.menu_stamp.clear();
                    this.keep(cx);
                    match d.note.clone() {
                        Some(note) => this.flash(note, cx),
                        None => this.toast = None,
                    }
                    this.set_design(d, Some(path), cx);
                    let name = this.to_select.take();
                    this.select_named(name, cx);
                }
                Err(e) => this.flash(e, cx),
            });
        })
        .detach();
    }

    pub fn set_design(&mut self, d: Design, file: Option<PathBuf>, cx: &mut Context<Self>) {
        self.solo = None;
        if let Err(e) = self.save_setup() {
            self.flash(format!("The last simulation setup could not be saved: {e}"), cx);
        }
        self.simulation = Simulation::new(&d);
        self.shows = Shows::new(&d);
        self.design = Arc::new(d);
        self.edition += 1;
        self.file = file;
        self.pick = Pick::Nothing;
        self.tool = "select";
        (self.hovered, self.pointer, self.clicked) = (None, None, None);
        (self.mark, self.measure) = (None, None);
        self.board_opened(cx);
        self.set_sheet(0, cx);
        match (self.design.has_board, self.design.sheets.is_empty()) {
            (false, false) => self.set_view(View::Schematic, cx),
            _ if self.view == View::Simulate => self.simulate(self.sim, cx),
            (true, true) => self.set_view(View::Board, cx),
            _ => {}
        }
        self.fill_list(cx);
        cx.notify();
    }

    fn save_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.dock_csv() else {
            self.flash("Open a table first.", cx);
            return;
        };
        let what = if self.dock.grouped && self.set.layout.dock == Some(Dock::Parts) {
            "bom"
        } else {
            self.dock_name()
        };
        let name = format!("{}-{what}.csv", self.design.name.replace([' ', '/'], "-"));
        self.save_as(name, move || Ok(text.into_bytes()), window, cx);
    }

    /// Asks where a file should go and writes it there.
    pub fn save_as(
        &mut self,
        name: String,
        make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let folder = self.file.as_deref().and_then(Path::parent).map_or(home, Path::to_owned);
        let asked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let write = move || std::fs::write(&path, make()?).map_err(|e| e.to_string());
            let done = cx.background_spawn(async move { write() }).await;
            let _ = this.update(cx, |this, cx| match done {
                Ok(()) => this.flash(format!("Saved {name}."), cx),
                Err(e) => this.flash(format!("Could not save {name}: {e}"), cx),
            });
        })
        .detach();
    }

    // ---- commands ----

    /// Whether a command means anything in this view.
    pub fn applies(&self, c: &Command) -> bool {
        match c.place {
            Place::Anywhere => true,
            Place::Board => self.view != View::Schematic,
            Place::Schematic => self.sheet_active(),
            Place::ThreeD => self.solid_on && self.view != View::Schematic,
        }
    }

    pub fn available(&self, id: &str) -> bool {
        let has_table = !matches!(self.set.layout.dock, None | Some(Dock::Rules | Dock::Drc | Dock::Erc));
        index(id).is_some_and(|i| COMMANDS[i].ready)
            && match id {
                "csv" => has_table,
                "recent" => !self.set.recent.is_empty(),
                "similar" => !matches!(self.pick, Pick::Nothing | Pick::Net(_) | Pick::Drawn(_)),
                "upsheet" => self.parent_sheet().is_some(),
                _ => true,
            }
    }

    pub fn ticked(&self, id: &str) -> bool {
        let l = &self.set.layout;
        let sim = |s| self.view == View::Simulate && self.sim == s;
        let panel = |id: &str| Panel::ALL.into_iter().find(|p| panel_id(*p) == id);
        match id {
            "vsch" => self.view == View::Schematic,
            "vsplit" => self.view == View::Split && !l.twin,
            "vtwin" => self.view == View::Split && l.twin,
            "vboard" => self.view == View::Board,
            "d2" => !self.three_d,
            "d3" => self.three_d,
            "ortho" => !self.body.flat,
            "bodies" => self.body.parts,
            "lall" => self.shows.others == Others::Show,
            "ldim" => self.shows.others == Others::Dim,
            "lonly" => self.shows.others == Others::Hide,
            "simdrop" => sim(Sim::Drop),
            "simcurrent" => sim(Sim::Current),
            "simheat" => sim(Sim::Heat),
            "simsig" => sim(Sim::Signals),
            "sideleft" => !l.off[0],
            "sideright" => !l.off[1],
            _ => id.strip_prefix("panel-").and_then(panel).is_some_and(|p| l.is_on(p)),
        }
    }

    pub fn run(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = index(id).map(|i| &COMMANDS[i]) else {
            return;
        };
        self.held = None;
        self.close(window, cx);
        if !c.ready {
            self.flash(format!("{} is not built yet.", c.title), cx);
            return;
        }
        // Results can be seen from below as well.
        let stays = self.view == View::Simulate && id == "flip";
        if c.place == Place::Board && matches!(self.view, View::Schematic | View::Simulate) && !stays {
            self.set_view(View::Board, cx);
        }
        let sim = |this: &mut Self, s, cx: &mut Context<Self>| {
            this.simulate(s, cx);
        };
        match id {
            "vsch" => self.set_view(View::Schematic, cx),
            "vsplit" | "vtwin" => {
                self.set.layout.twin = id == "vtwin";
                self.set_view(View::Split, cx);
                self.keep(cx);
            }
            "vboard" => self.set_view(View::Board, cx),
            "d2" => self.three_d = false,
            "d3" => {
                self.three_d = true;
                if self.view == View::Schematic || self.signals() || (self.view == View::Split && self.set.layout.twin)
                {
                    self.set_view(View::Board, cx);
                }
            }
            "fit" => match self.active() {
                On::Solid => self.solid(cx, |s| s.eye.fit()),
                on => self.move_view(on, cx, Eye::fit),
            },
            "see-top" | "see-bottom" | "see-iso" | "ortho" | "bodies" => self.solid_run(id, cx),
            "flip" => self.turn_over(cx),
            "upsheet" => {
                if let Some(up) = self.parent_sheet() {
                    self.set_sheet(up, cx);
                }
            }
            "others" => {
                self.shows.others = match self.shows.others {
                    Others::Show => Others::Dim,
                    Others::Dim => Others::Hide,
                    Others::Hide => Others::Show,
                }
            }
            "lall" => self.shows.others = Others::Show,
            "ldim" => self.shows.others = Others::Dim,
            "lonly" => self.shows.others = Others::Hide,
            "down" => self.step_layer(1, cx),
            "up" => self.step_layer(-1, cx),
            "similar" => self.select_similar(cx),
            "props" => self.relay(cx, |l| l.show(Panel::Props, true)),
            "find" => self.open_palette(None, window, cx),
            "jumppart" => self.open_palette(Some(Kind::Part), window, cx),
            "jumpnet" => self.open_palette(Some(Kind::Net), window, cx),
            "viewopts" => self.open_pop(Pop::View, None, window, cx),
            "filter" => self.open_pop(Pop::Filter, None, window, cx),
            "layout" => self.open_pop(Pop::Layout, None, window, cx),
            "looks" => self.open_pop(Pop::Looks, None, window, cx),
            "toolbar" => self.open_pop(Pop::Tools, None, window, cx),
            "keys" => self.open_over(What::Keys, Rect::default(), window, cx),
            "about" => self.open_over(What::About, Rect::default(), window, cx),
            "recent" => self.open_recent(window, cx),
            "drc" => self.show_dock(Dock::Drc, window, cx),
            "erc" => self.show_dock(Dock::Erc, window, cx),
            "nets" => self.show_dock(Dock::Nets, window, cx),
            "rules" => self.show_dock(Dock::Rules, window, cx),
            "parts" | "bom" => {
                self.dock.grouped = id == "bom";
                self.show_dock(Dock::Parts, window, cx);
            }
            "tracks" => self.show_dock(Dock::Tracks, window, cx),
            "vias" => self.show_dock(Dock::Vias, window, cx),
            "stack" => self.show_dock(Dock::Stack, window, cx),
            "csv" => self.save_table(window, cx),
            "image" => self.save_picture(window, cx),
            "simdrop" => sim(self, Sim::Drop, cx),
            "simcurrent" => sim(self, Sim::Current, cx),
            "simheat" => sim(self, Sim::Heat, cx),
            "simsig" => sim(self, Sim::Signals, cx),
            "units" => {
                self.set.unit = if self.unit() == Unit::Mm { Unit::Mil } else { Unit::Mm };
                self.keep(cx);
            }
            "bare" => self.relay(cx, Layout::bare),
            "sideleft" => self.toggle_side(Side::Left, cx),
            "sideright" => self.toggle_side(Side::Right, cx),
            "theme" => self.restyle(cx, |l| {
                l.mode = if l.mode == Mode::Dark { Mode::Light } else { Mode::Dark };
            }),
            "open" => self.ask_open(window, cx),
            "quit" => cx.quit(),
            _ => {
                if let Some(name) = id.strip_prefix("lay-").filter(|n| BUILT_IN.contains(n)) {
                    self.use_layout(built_in(name), cx);
                } else if let Some(p) = Panel::ALL
                    .into_iter()
                    .find(|p| id.strip_prefix("panel-") == Some(panel_id(*p)))
                {
                    self.relay(cx, |l| l.show(p, !l.is_on(p)));
                } else {
                    self.set_tool(id, window, cx);
                }
            }
        }
        cx.notify();
    }

    // ---- keys ----

    /// True when the key was used here and should go no further.
    fn key(&mut self, e: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &e.keystroke;
        let plain = !k.modifiers.modified();
        if self.capture.is_some() {
            self.capture_key(chord(k), cx);
            return true;
        }
        if self.drag.is_some() && k.key == "escape" {
            self.end_drag(false, window, cx);
            return true;
        }
        if self.over.as_ref().is_some_and(|o| o.closing.is_none()) {
            return self.over_key(k, window, cx);
        }
        let typing = e.context_stack.iter().any(|c| c.contains("Input"));
        if typing {
            // Escape and Tab leave the box; the box and the system's own shortcuts get the rest.
            if k.key == "escape" && plain {
                self.focus.focus(window, cx);
                return true;
            }
            return false;
        }
        let Some(chord) = chord(k) else { return false };
        let on_drawing = [&self.focus, &self.panes_focus[0], &self.panes_focus[1]]
            .iter()
            .any(|f| f.is_focused(window));
        if self.held.is_none() && matches!(chord.as_str(), "Space" | "Enter") && !on_drawing {
            return false;
        }
        let held = self.held.take().map(|h| h.0);
        match self.keys.press(held.as_deref(), &chord, |c| self.applies(c)) {
            Press::Run(id) => self.run(id, window, cx),
            Press::Wait(first) => {
                self.held = Some((first, Instant::now()));
                self.held_timer = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(ms(6000)).await;
                    let _ = this.update(cx, |this, cx| {
                        this.held = None;
                        cx.notify();
                    });
                }));
            }
            Press::Cancel => {}
            Press::Nothing if chord == "Escape" => {
                if self.tool != "select" {
                    self.set_select(cx);
                } else {
                    self.select(Pick::Nothing, true, cx);
                }
            }
            Press::Nothing if chord == "Shift+F10" || chord == "Contextmenu" => {
                let at = self.shown.panes[usize::from(!self.sheet_active())];
                self.canvas_menu(at.x + at.w / 2., at.y + at.h / 2., window, cx);
            }
            Press::Nothing
                if self.panes_focus[1].is_focused(window) && self.drawing_key(self.on_pane(1), &chord, cx) => {}
            Press::Nothing
                if self.panes_focus[0].is_focused(window) && self.drawing_key(self.on_pane(0), &chord, cx) => {}
            Press::Nothing => return false,
        }
        cx.notify();
        true
    }

    pub fn rekeyed(&mut self, id: &'static str, keys: &str, cx: &mut Context<Self>) {
        let note = match self.keys.set(id, keys) {
            Changed::Set => "Shortcut changed.".to_owned(),
            Changed::Cleared => "Shortcut cleared.".to_owned(),
            Changed::Blocked => format!(
                "{} already does something on its own, so {} cannot be typed.",
                show(keys.split(' ').next().unwrap_or_default()),
                show(keys)
            ),
            Changed::Lost(l) => {
                let more = l.len().saturating_sub(2);
                let names = l.iter().take(2).copied().collect::<Vec<_>>().join(" and ");
                let more = if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                };
                let keys = if l.len() > 1 { "their keys" } else { "its key" };
                format!("Set. {names}{more} lost {keys}.")
            }
        };
        self.keys_changed(cx);
        self.flash(note, cx);
    }

    // ---- the system's menu bar ----

    /// Hands the menus to the system again when a tick, a shortcut or the view has changed.
    fn native_menus(&mut self, cx: &mut Context<Self>) {
        if self.own_menus && !cfg!(target_os = "macos") {
            return;
        }
        let schematic = self.sheet_active();
        let mut stamp = vec![schematic];
        for (m, _) in MENUS.iter().enumerate() {
            for id in menu_items(m, schematic) {
                stamp.extend([self.ticked(id), self.available(id)]);
            }
        }
        if stamp == self.menu_stamp {
            return;
        }
        self.menu_stamp = stamp;
        let menus = MENUS.iter().enumerate().map(|(m, (name, _))| {
            let mut items: Vec<MenuItem> = menu_items(m, schematic).iter().map(|id| self.native_item(id)).collect();
            if m == 0 && cfg!(target_os = "macos") {
                let services = MenuItem::os_submenu("Services", gpui::SystemMenuType::Services);
                let at = items.len().saturating_sub(1);
                items.splice(at..at, [services, MenuItem::separator()]);
            }
            Menu::new(*name).items(items)
        });
        let menus: Vec<Menu> = menus.collect();
        cx.set_menus(menus);
    }

    fn native_item(&self, id: &'static str) -> MenuItem {
        let Some(c) = index(id).map(|i| &COMMANDS[i]) else {
            return MenuItem::separator();
        };
        if id == "recent" {
            let files = self.set.recent.iter().map(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                MenuItem::action(name, OpenRecent { path: p.clone() })
            });
            return MenuItem::submenu(Menu::new(c.title).items(files).disabled(self.set.recent.is_empty()));
        }
        // The system can only show a key it can press itself, so pairs and plain letters go in the
        // name.
        let first = self.keys.of(id).first();
        let can = self.available(id);
        let native = can && first.is_some_and(|k| self.keys.native().iter().any(|(i, _)| *i == id) && !k.contains(' '));
        let name = match first {
            Some(k) if !native => format!("{}   ({})", c.title, show(k)),
            _ => c.title.to_owned(),
        };
        let name = if id == "about" || id == "quit" {
            format!("{} {}", c.title, crate::NAME)
        } else {
            name
        };
        let item = if can {
            MenuItem::action(name, Run { id })
        } else {
            MenuItem::action(name, Unready { id })
        };
        item.checked(self.ticked(id)).disabled(!can)
    }

    // ---- dragging ----

    pub fn drag_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let far = |from: &Point<Pixels>| {
            let d = at - *from;
            f32::from(d.x).hypot(f32::from(d.y)) >= 7.
        };
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        match &mut self.drag {
            Some(Drag::Gap {
                gap,
                from,
                layout,
                frame,
            }) => {
                let d = at - *from;
                self.set.layout = layout.resized(*gap, frame, d.x.into(), d.y.into());
                self.moving = None;
            }
            Some(Drag::Panel {
                panel,
                from,
                at: now,
                drop,
            }) => {
                if now.is_none() && !far(from) {
                    return;
                }
                *now = Some(at);
                *drop = self.set.layout.spot(*panel, &self.frame, x, y);
            }
            Some(Drag::Pane { from, at: now, .. }) => {
                if now.is_none() && !far(from) {
                    return;
                }
                *now = Some(at);
            }
            Some(Drag::Drawing { .. }) => return self.drawing_drag(at, cx),
            None => return,
        }
        cx.notify();
    }

    pub fn end_drag(&mut self, land: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some(Drag::Gap { layout, .. }) => {
                if !land {
                    self.set.layout = *layout;
                }
                self.keep(cx);
            }
            Some(Drag::Panel {
                panel,
                drop: Some(d),
                at: Some(_),
                ..
            }) if land => {
                self.relay(cx, |l| l.apply(panel, d.go));
                let note = match d.go {
                    Move::To(s, _) => Some(format!("{} moved to the {}.", panel.title(), s.name())),
                    Move::Join(to) => Some(format!("{} is now a tab beside {}.", panel.title(), to.title())),
                    Move::Stay => None,
                };
                // Seen by everyone else, so only told to a screen reader through the toast.
                if let Some(n) = note.filter(|_| cx.reduce_motion()) {
                    self.flash(n, cx);
                }
            }
            Some(Drag::Pane {
                second, at: Some(at), ..
            }) if land => {
                let other = self.shown.panes[usize::from(!second)];
                if other.contains(at.x.into(), at.y.into()) {
                    self.relay(cx, |l| {
                        l.swap = !l.swap;
                        l.split = 1. - l.split;
                    });
                }
            }
            Some(d @ Drag::Drawing { .. }) if land => self.drawing_up(d, window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Follows the pointer anywhere in the window while something is dragged.
    fn drag_layer(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let held = self.drag.as_ref()?.button();
        let (style, block) = match self.drag.as_ref()? {
            Drag::Drawing { button, moved, .. } => {
                let pans = *moved && *button != MouseButton::Left;
                (CursorStyle::ClosedHand, pans)
            }
            Drag::Gap { gap, .. } => {
                let flat = match gap {
                    Gap::Side(s) => *s == Side::Bottom,
                    Gap::Panel(p) => self.set.layout.side_of(*p) != Side::Bottom,
                    Gap::Split => self.set.layout.stack,
                };
                (
                    if flat {
                        CursorStyle::ResizeUpDown
                    } else {
                        CursorStyle::ResizeLeftRight
                    },
                    true,
                )
            }
            Drag::Panel { at, .. } | Drag::Pane { at, .. } => (CursorStyle::ClosedHand, at.is_some()),
        };
        let view = cx.entity();
        Some(
            canvas(
                // Blocks the buttons under it only once the drag has begun, so a click still counts.
                move |b, window, _| block.then(|| window.insert_hitbox(b, HitboxBehavior::BlockMouse)),
                move |_, hit, window, _| {
                    if hit.is_some() {
                        window.set_window_cursor_style(style);
                    }
                    let up = view.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase.capture() {
                            view.update(cx, |this, cx| {
                                if e.pressed_button == Some(held) {
                                    this.drag_to(e.position, cx);
                                } else {
                                    // The button came up outside the window.
                                    this.end_drag(false, window, cx);
                                }
                            });
                        }
                    });
                    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                        if phase.capture() && e.button == held {
                            up.update(cx, |this, cx| this.end_drag(true, window, cx));
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        )
    }

    // ---- lists ----

    /// Works out which nets or parts the browser lists.
    pub fn fill_list(&mut self, cx: &mut Context<Self>) {
        let ask = self.inputs.browse.read(cx).value().trim().to_lowercase();
        let d = &self.design;
        let all = |n: usize, has: &dyn Fn(usize) -> bool| -> Vec<u32> {
            (0..n).filter(|i| ask.is_empty() || has(*i)).map(|i| i as u32).collect()
        };
        self.rows = match self.list {
            List::Nets => all(d.facts.net_list.len(), &|i| {
                d.net_name(d.facts.net_list[i]).to_lowercase().contains(&ask)
            }),
            List::Parts => all(d.facts.part_list.len(), &|i| {
                let f = &d.board.footprints[d.facts.part_list[i]];
                format!("{} {}", f.reference(), f.value()).to_lowercase().contains(&ask)
            }),
            List::Sheets => d.facts.sheet_list.iter().map(|l| l.at as u32).collect(),
        };
        cx.notify();
    }

    /// The row of the browser that holds the selection.
    pub fn list_row(&self) -> Option<usize> {
        let f = &self.design.facts;
        let at = |want: &dyn Fn(usize) -> bool| self.rows.iter().position(|r| want(*r as usize));
        match self.list {
            List::Nets => {
                let n = self.picked_net()?;
                at(&|i| f.net_list[i] == n)
            }
            List::Parts => {
                let p = self.picked_parts().first()?;
                at(&|i| f.part_list[i] == *p)
            }
            List::Sheets => at(&|i| i == self.sheet),
        }
    }

    pub fn list_pick(&mut self, row: usize, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&i) = self.rows.get(row) else { return };
        self.list_focus.focus(window, cx);
        let f = &self.design.facts;
        match self.list {
            List::Nets => self.select(Pick::Net(f.net_list[i as usize]), true, cx),
            List::Parts => {
                let p = f.part_list[i as usize];
                if add {
                    self.toggle_part(p, cx);
                } else {
                    self.select(Pick::Parts(vec![p]), true, cx);
                }
            }
            List::Sheets => self.show_sheet(i as usize, cx),
        }
        cx.notify();
    }

    pub fn part_side(&self, i: usize) -> &'static str {
        if self.design.board.footprints[i].side == BoardSide::Bottom {
            "Bottom"
        } else {
            "Top"
        }
    }

    pub fn part_footprint(&self, i: usize) -> &str {
        footprint_name(&self.design.board.footprints[i].library)
    }
}

pub fn panel_id(p: Panel) -> &'static str {
    match p {
        Panel::Layers => "layers",
        Panel::Browse => "browse",
        Panel::Props => "props",
        Panel::Health => "health",
        Panel::History => "history",
        Panel::Tables => "tables",
    }
}

/// Puts something at a place in the window.
pub fn place(r: Rect) -> gpui::Div {
    div().absolute().left(px(r.x)).top(px(r.y)).w(px(r.w)).h(px(r.h))
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let began = Instant::now();
        self.native_menus(cx);
        let title = format!("{} – {}", self.design.name, crate::NAME);
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }

        let size = window.viewport_size();
        let size = (f32::from(size.width), f32::from(size.height));
        self.frame = self.set.layout.arrange(size, self.panes(), &self.natural);
        if let Some((time, ease)) = self.next_move.take()
            && !cx.reduce_motion()
            && self.shown.bar.w > 0.
        {
            self.moving = Some(Moving {
                from: self.shown.clone(),
                at: Instant::now(),
                time,
                ease,
            });
        }

        // Where each thing is on its way from the old place to the new one.
        let mut now = Shown {
            panels: self.frame.panels.clone(),
            bar: self.frame.bar,
            panes: self.frame.panes,
        };
        let mut leaving = vec![];
        let mut fade = 1.;
        let mut fresh = vec![];
        if let Some(m) = &self.moving {
            let p = progress(m.at, m.time, window, cx);
            if p >= 1. {
                self.moving = None;
            } else {
                let k = m.ease.sample(p);
                fade = Easing::EaseOut.sample((p * m.time as f32 / 200.).min(1.));
                for (panel, _, r) in &mut now.panels {
                    match m.from.panels.iter().find(|f| f.0 == *panel) {
                        Some(f) => *r = f.2.mix(r, k),
                        None => fresh.push(*panel),
                    }
                }
                if fade < 1. {
                    leaving.extend(
                        m.from
                            .panels
                            .iter()
                            .filter(|f| self.frame.panel(f.0).is_none())
                            .cloned(),
                    );
                }
                now.bar = m.from.bar.mix(&now.bar, k);
                for (r, f) in now.panes.iter_mut().zip(&m.from.panes) {
                    *r = f.mix(r, k);
                }
            }
        }
        self.shown = now.clone();

        let mut panels = vec![];
        for (list, out) in [(&leaving, true), (&now.panels, false)] {
            for (p, tabs, r) in list {
                let o = if out {
                    1. - fade
                } else if fresh.contains(p) {
                    fade
                } else {
                    1.
                };
                panels.push(self.panel(*p, tabs, *r, o, window, cx));
            }
        }
        let gaps: Vec<_> = self
            .frame
            .gaps
            .clone()
            .into_iter()
            .map(|(g, r)| self.gap_handle(g, r, cx))
            .collect();

        let t = self.t.clone();
        let hint = t.act.opacity(0.26);
        let bar = self.toolbar(now.bar, window, cx);
        let probe = self.probe.clone();
        div()
            .id("window")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .capture_any_mouse_down(|e, _, cx| cx.set_global(Pressed(e.position)))
            .on_action(cx.listener(|this, a: &Run, window, cx| this.run(a.id, window, cx)))
            .on_action(cx.listener(|this, a: &OpenRecent, _, cx| this.open(a.path.clone(), cx)))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(t.base)
            .text_color(t.ink)
            .font_family("Geist")
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .text_size(px(12.5))
            .line_height(px(17.5))
            .child(self.title_bar(window, cx))
            .children(self.drawings(now.panes, cx))
            .child(bar)
            .children(panels)
            .children(gaps)
            .child(self.status(window, cx))
            .children(self.carried(window, cx))
            .children(self.hint_bar(window, cx))
            .children(self.over_view(window, cx))
            .children(self.toast_view(window, cx))
            .children(self.drag_layer(cx))
            .child(
                div()
                    .id("drop")
                    .absolute()
                    .size_full()
                    .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(hint))
                    .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| {
                        if let Some(p) = files.paths().first() {
                            this.open(p.clone(), cx);
                        }
                    })),
            )
            .when_some(probe, |s, probe| {
                s.child(canvas(|_, _, _| {}, move |_, _, _, _| probe(began)))
            })
    }
}

/// A window for tests.
#[cfg(test)]
pub fn open(d: Design, cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
    cx.update(gpui_base::init);
    cx.add_window_view(|window, cx| {
        let mut w = Workspace::new(d, (Settings::default(), None), true, window, cx);
        // So that no test writes to the settings of whoever runs it.
        w.store = None;
        w
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{Board, Schematic};
    use gpui::{Modifiers, TestAppContext, point, size};

    /// A board of nothing, a schematic with no board and a full design must all be shown.
    #[gpui::test]
    fn every_command_draws_with_any_design(cx: &mut TestAppContext) {
        let full = crate::example::design();
        let only_sheets = Design::new(Board::default(), full.schematic.clone());
        let only_board = Design::new(full.board.clone(), Schematic::default());
        let nothing = Design::new(Board::default(), Schematic::default());
        let (view, cx) = open(nothing, cx);
        for (n, d) in [None, Some(only_sheets), Some(only_board), Some(full)]
            .into_iter()
            .enumerate()
        {
            if let Some(d) = d {
                view.update(cx, |this, cx| this.set_design(d, None, cx));
            }
            for wide in [900., 1480.] {
                cx.simulate_resize(size(px(wide), px(560.)));
                for start in ["vsch", "vsplit", "vboard", "simdrop"] {
                    for c in COMMANDS.iter().filter(|c| !["quit", "open", "csv"].contains(&c.id)) {
                        view.update_in(cx, |this, window, cx| {
                            this.run(start, window, cx);
                            this.run(c.id, window, cx);
                        });
                        cx.run_until_parked();
                    }
                }
            }
            if n == 3 {
                for pick in [
                    Pick::Net(NetId(1)),
                    Pick::Tracks(vec![0, 1]),
                    Pick::Vias(vec![0]),
                    Pick::Parts(vec![0]),
                    Pick::Parts(vec![0, 1]),
                ] {
                    view.update(cx, |this, cx| this.select(pick, false, cx));
                    cx.run_until_parked();
                }
            }
        }
    }

    #[gpui::test]
    fn a_header_dragged_across_moves_its_panel(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        let at = |x: f32, y: f32| point(px(x), px(y));
        let left = MouseButton::Left;
        cx.simulate_mouse_down(at(60., 59.), left, Modifiers::default());
        cx.simulate_mouse_move(at(700., 300.), left, Modifiers::default());
        cx.simulate_mouse_move(at(1300., 500.), left, Modifiers::default());
        cx.simulate_mouse_up(at(1300., 500.), left, Modifiers::default());
        view.update(cx, |this, _| {
            assert_eq!(this.set.layout.side_of(Panel::Layers), Side::Right)
        });
    }

    #[gpui::test]
    fn keys_go_to_commands_or_to_what_is_being_typed(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        cx.simulate_keystrokes("r m");
        view.update(cx, |this, _| assert_eq!(this.tool, "measure"));
        cx.simulate_keystrokes("escape");
        view.update(cx, |this, _| assert_eq!(this.tool, "select"));

        view.update_in(cx, |this, window, cx| {
            this.inputs.browse.update(cx, |i, cx| i.focus(window, cx))
        });
        cx.simulate_input("pt");
        view.update(cx, |this, cx| {
            assert_eq!(this.tool, "select");
            assert_eq!(this.inputs.browse.read(cx).value().as_ref(), "pt");
        });
    }

    #[test]
    fn a_shift_click_adds_and_takes_away() {
        let parts = |l: &[usize]| Pick::Parts(l.to_vec());
        assert_eq!(parts(&[1, 2]).joined(parts(&[3])), parts(&[1, 2, 3]));
        assert_eq!(parts(&[1, 2]).joined(parts(&[1])), parts(&[2]));
        assert_eq!(parts(&[1]).joined(parts(&[1])), Pick::Nothing);
        assert_eq!(parts(&[1]).joined(Pick::Vias(vec![1])), Pick::Vias(vec![1]));
        assert_eq!(parts(&[4, 1]).merged(parts(&[1, 2])), parts(&[4, 1, 2]));
        assert!(parts(&[1, 2]).holds(&parts(&[2])) && !Pick::Nothing.holds(&parts(&[2])));
        assert_eq!(Pick::Net(NetId(1)).joined(Pick::Net(NetId(1))), Pick::Nothing);
    }

    #[test]
    fn a_saved_view_fits_a_board_with_other_layers() {
        let mut shows = Shows::new(&crate::example::design());
        let mut saved = shows.save();
        saved.layer = 5;
        saved.seen = vec![false; 2];
        saved.strength[0] = f32::NAN;
        saved.extras = vec!["fab".into(), "gone".into()];
        shows.load(&saved);
        assert_eq!(shows.seen, [false, false, true, true, true, true, true, true]);
        assert_eq!((shows.layer, shows.strength[0]), (5, 1.));
        assert_eq!(shows.extras, BTreeSet::from(["fab"]));
        let mut none = Shows::new(&Design::new(Board::default(), Schematic::default()));
        none.load(&saved);
        assert_eq!((none.layer, none.seen.len()), (0, 0));
    }
}
