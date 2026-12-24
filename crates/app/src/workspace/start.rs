//! Making the window.

use std::{collections::BTreeMap, sync::Arc, time::Instant};

use gpui::{AppContext, Context, Point, Role, UniformListScrollHandle, Window};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use crate::{
    design::Design,
    drawings::{
        board::{self, SharedBoardOnCard},
        board_3d::{self, Options3d},
        schematic,
        shows::BoardShows,
    },
    keys::Keys,
    layout::Frame,
    panels::{browse::BrowseList, tables::TablesPanel},
    settings::{self, Settings},
    simulate::{ResultKind, Simulation},
    theme::Theme,
    workspace::{Inputs, Workspace, motion::DrawnPlaces, selection::Selection, views::View},
};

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
                    this.fill_browser(cx);
                }
            }),
            cx.subscribe_in(&inputs.dock, window, |this, input, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    let ask = input.read(cx).value().to_string();
                    this.filter_table(ask);
                    cx.notify();
                }
            }),
            cx.subscribe_in(&inputs.palette, window, |this, _, e: &InputEvent, window, cx| match e {
                InputEvent::Change => this.search_palette(cx),
                InputEvent::PressEnter { .. } => this.run_palette_row(None, window, cx),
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
                    .update(cx, |this, cx| this.key_pressed(e, window, cx))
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
                    this.save_settings_soon(cx);
                }
            }),
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            cx.on_app_quit(|this, _| {
                this.save_settings();
                // There is no window left to say so in.
                if let Err(e) = this.save_setup() {
                    eprintln!("Could not save the simulation setup: {e}");
                }
                async {}
            }),
        ];

        let loaded = SharedBoardOnCard::default();
        let simulation = Simulation::new(&design);
        let base_keys = cx.key_bindings().borrow().bindings().cloned().collect();
        let mut this = Self {
            shows: BoardShows::new(&design),
            board: board::canvas(design.scene.clone(), loaded.clone(), cx),
            solid: board_3d::canvas_of(&design, loaded.clone(), cx),
            solid_at: 1,
            solid_on: false,
            body: Options3d::default(),
            loaded,
            paper: schematic::canvas(design.sheets.first().cloned().flatten(), cx),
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
            sim: ResultKind::Drop,
            simulation,
            tool: "select",
            pick: Selection::Nothing,
            picked_at: Instant::now(),
            sheet: 0,
            on_sheet: false,
            list: BrowseList::Nets,
            rows: vec![],
            shut: ["Copper by layer", "Stackup", "Library", "Rules", "Method"].into(),
            all_pins: false,
            rule_tab: 0,
            dock: TablesPanel::default(),
            frame: Frame::default(),
            shown: DrawnPlaces::default(),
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
        this.style_text_boxes(cx);
        this.bind_keys(cx);
        this.fill_browser(cx);
        if let Some(note) = note {
            this.flash(note, cx);
        }
        this
    }
}
