//! Making the window.

use std::{collections::BTreeMap, sync::Arc, time::Instant};

use gpui::{AppContext, Context, Role, Subscription, Window};
use gpui_base::input::{InputAccessibility, InputEvent, InputState, TextareaState};

use crate::{
    board_setup::{ClassesPage, LimitsPage, SetupPage, SignalsPage, StackPage, TestingPage},
    board_update::BoardUpdate,
    bom::Bom,
    checks::Checks,
    design::Design,
    design_rules::DesignRules,
    drafting::Drafting,
    drawings::{
        board::{self, SharedBoardOnCard},
        board_3d::Board3d,
        pointer::Pointer,
        schematic,
        shows::BoardShows,
    },
    editing::{Editing, Then},
    export::Export,
    keys::Keys,
    layout::Frame,
    net_rules::NetRulesPanel,
    outlines::Outlines,
    panels::{browse::Browser, tables::TablesPanel},
    part_names::PartNames,
    parts::PartBrowser,
    refilling::Refilling,
    routing::Routing,
    settings::{Settings, keep::SettingsFile},
    sheet_tools::SheetTools,
    simulate::{ResultKind, Simulation},
    theme::Theme,
    workspace::{Inputs, Workspace, motion::Sliding, selection::Selection, views::View},
};

impl Workspace {
    /// `note` is something to tell the user about the settings, such as that they were damaged.
    pub(crate) fn new(
        design: Design,
        (settings, note): (Settings, Option<String>),
        own_menus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inputs = Inputs::new(window, cx);
        let subscriptions = Self::subscribe(&inputs, window, cx);
        let on_card = SharedBoardOnCard::default();
        let simulation = Simulation::new(&design);
        // One drawing at a time, until both are asked for.
        let view = match design.has_board || design.sheets.is_empty() {
            true => View::Board,
            false => View::Schematic,
        };
        let base_keys = cx.key_bindings().borrow().bindings().cloned().collect();
        let mut this = Self {
            board_shows: BoardShows::opened(&design, &settings),
            board_canvas: board::canvas(design.scene.clone(), on_card.clone(), cx),
            board_3d: Board3d::new(&design, on_card.clone(), cx),
            on_card,
            lighting: None,
            sheet_canvas: schematic::canvas(design.sheets.first().cloned().flatten(), cx),
            sheet: 0,
            on_sheet: false,
            by_tab: false,
            pointer: Pointer::default(),
            drag: None,
            editing: Editing::new(&design),
            drafting: Drafting::new(&design),
            refilling: Refilling::default(),
            routing: Routing::default(),
            copper_jobs: Default::default(),
            fanning: Default::default(),
            layout_needs: Default::default(),
            acting: None,
            autoplacing: Default::default(),
            silkscreen: Default::default(),
            report: None,
            autorouting: Default::default(),
            board_update: BoardUpdate::default(),
            compare: Default::default(),
            versions: Default::default(),
            assistant: Default::default(),
            datasheets: Default::default(),
            circuit: Default::default(),
            proposals: Default::default(),
            dxf: Default::default(),
            export: Export::new(&design),
            title_block: Default::default(),
            sheet_shapes: Default::default(),
            blocks: Default::default(),
            parts: PartBrowser::new(cx),
            making: Default::default(),
            footprint: Default::default(),
            symbol: Default::default(),
            bom: Bom::default(),
            assembly: None,
            design: Arc::new(design),
            edition: 0,
            connections: None,
            connecting: None,
            checks: Checks::default(),
            connect_again: false,
            connected: 0,
            file: None,
            select_when_open: None,
            run_when_open: vec![],
            keys: Keys::new(settings.key_set, settings.keys.clone()),
            base_keys,
            capture: None,
            held: None,
            tool_hold: None,
            theme: Theme::new(&settings.looks),
            settings,
            settings_file: SettingsFile::new(),
            release: Default::default(),
            nightlies: Default::default(),
            start: Default::default(),
            view,
            split_in_3d: false,
            tool: "select",
            sheet_tools: SheetTools::default(),
            find_text: Default::default(),
            outlines: Outlines::default(),
            selection: Selection::Nothing,
            selected_at: Instant::now(),
            result_kind: ResultKind::Drop,
            simulation,
            frame: Frame::default(),
            strip_places: Default::default(),
            sliding: Sliding::default(),
            browser: Browser::new(cx),
            part_names: PartNames::default(),
            solo: None,
            all_pins: false,
            colouring: None,
            kept_clear: None,
            setup_page: SetupPage::default(),
            settings_page: Default::default(),
            on_board_page: false,
            pointed_setting: None,
            stack_page: StackPage::default(),
            classes_page: ClassesPage::default(),
            limits_page: LimitsPage::default(),
            net_rules: NetRulesPanel::default(),
            design_rules: DesignRules::default(),
            signals_page: SignalsPage::default(),
            testing_page: TestingPage::default(),
            tables: TablesPanel::default(),
            scrolls: BTreeMap::new(),
            overlay: None,
            toast: None,
            inputs,
            entered: None,
            focus: cx.focus_handle(),
            panes_focus: [cx.focus_handle(), cx.focus_handle()],
            tables_focus: cx.focus_handle(),
            assistant_focus: cx.focus_handle(),
            own_menus,
            menu_stamp: Default::default(),
            title: Default::default(),
            probe: None,
            _subscriptions: subscriptions,
        };
        this.bring_arrangement();
        this.focus.focus(window, cx);
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.may_go(Then::Close, window, cx))
                .unwrap_or(true)
        });
        this.style_text_boxes(cx);
        this.system_mode_changed(window, cx);
        if this.settings.less_motion {
            cx.set_reduce_motion(true);
        }
        this.bind_keys(cx);
        this.fill_browser(cx);
        this.connect(cx);
        this.watch_new_schematic(cx);
        this.follow_sheet_style(cx);
        if let Some(note) = note {
            this.flash(note, cx);
        }
        this
    }

    /// What the window listens to.
    fn subscribe(inputs: &Inputs, window: &mut Window, cx: &mut Context<Self>) -> Vec<Subscription> {
        let weak = cx.weak_entity();
        let (leaving, handle) = (weak.clone(), window.window_handle());
        vec![
            cx.subscribe_in(&inputs.browse, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::Change) {
                    this.list_rows(cx);
                }
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.choose_first_match(window, cx);
                }
            }),
            cx.subscribe_in(&inputs.tables, window, |this, input, e: &InputEvent, _, cx| {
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
            cx.subscribe_in(&inputs.settings, window, |this, _, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    this.scroll("settings").set_offset(gpui::Point::default());
                    cx.notify();
                }
            }),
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
            cx.subscribe_in(&inputs.parts, window, |this, _, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    this.search_parts(cx);
                }
            }),
            cx.subscribe_in(
                &inputs.part_footprint,
                window,
                |this, _, e: &InputEvent, window, cx| match e {
                    InputEvent::PressEnter { .. } => this.enter_footprint(window, cx),
                    _ => this.footprints_asked(cx),
                },
            ),
            cx.subscribe_in(&inputs.preset, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.save_preset(window, cx);
                }
            }),
            cx.subscribe_in(&inputs.version, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.save_version(window, cx);
                }
            }),
            cx.subscribe_in(&inputs.block_name, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.save_block(window, cx);
                }
            }),
            cx.subscribe_in(&inputs.block_about, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.save_block(window, cx);
                }
            }),
            cx.subscribe_in(
                &inputs.block_find,
                window,
                |this, _, e: &InputEvent, window, cx| match e {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => this.take_first_block(window, cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(&inputs.find, window, |this, _, e: &InputEvent, window, cx| match e {
                InputEvent::Change => this.search_texts(cx),
                InputEvent::PressEnter { shift, .. } => this.step_to_text(!shift, window, cx),
                _ => {}
            }),
            cx.subscribe_in(&inputs.replace, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.replace_text(window, cx);
                }
            }),
            cx.subscribe_in(&inputs.document, window, |this, _, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.search_document(cx);
                }
            }),
            cx.subscribe_in(&inputs.ask, window, |this, _, e: &InputEvent, window, cx| match e {
                InputEvent::PressEnter { shift: false, .. } => this.ask_assistant(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.intercept_keystrokes(move |e, window, cx| {
                if weak
                    .update(cx, |this, cx| this.key_pressed(e, window, cx))
                    .is_ok_and(|used| used)
                {
                    cx.stop_propagation();
                }
            }),
            // From the Dock, or because the user logs off or shuts down.
            cx.on_app_should_quit(move |cx| {
                let asked = handle.update(cx, |_, window, cx| {
                    leaving.update(cx, |this, cx| {
                        let may = this.may_go(Then::Quit, window, cx);
                        if !may {
                            // The question may be behind other windows.
                            cx.activate(true);
                            window.activate_window();
                        }
                        may
                    })
                });
                asked.is_ok_and(|may| may.unwrap_or(true))
            }),
            cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
            cx.observe_window_bounds(window, |this, window, cx| {
                let b = window.window_bounds().get_bounds();
                let f = f32::from;
                let now = [f(b.origin.x), f(b.origin.y), f(b.size.width), f(b.size.height)];
                if this.settings.window != Some(now) {
                    this.settings.window = Some(now);
                    this.save_settings_soon(cx);
                }
            }),
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |this, window, cx| this.system_mode_changed(window, cx)),
            cx.on_app_quit(|this, _| {
                // There is no window left to say so in.
                if let Err(e) = this.save_setup() {
                    eprintln!("Couldn't save the simulation setup: {e}");
                }
                this.keep_glance();
                this.save_settings();
                async {}
            }),
        ]
    }
}

impl Inputs {
    fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let ask = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder(crate::assistant::HINT);
            s.set_accessibility(
                InputAccessibility::new(Some(Role::MultilineTextInput)).with_label(Some("Question".into())),
            );
            s
        });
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
        Self {
            browse: input("Filter nets"),
            tables: input("Filter"),
            palette: input("Search or run a command"),
            keys: input("Search by name or key"),
            settings: input("Search settings"),
            layout: input("Name this layout"),
            view: input("Name this view"),
            parts: input("Search by name, package or what it does"),
            part_footprint: input("Search footprints"),
            preset: input("Name these columns"),
            output_set: input("Name this set"),
            version: input("What changed"),
            block_name: input("Name"),
            block_about: input("Description"),
            block_find: input("Search blocks"),
            find: input("Find"),
            replace: input("Replace with"),
            document: input("Find in the datasheet"),
            ask,
        }
    }
}
