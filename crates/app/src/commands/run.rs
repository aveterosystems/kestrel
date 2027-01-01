//! Whether a command can be used now, whether it is ticked, and what it does.

use ecad_model::NetId;
use ecad_render::SymbolStyle;
use gpui::{Context, Window};

use crate::{
    board_setup::SetupPage,
    checks::Set,
    commands::{COMMANDS, Command, Place, index},
    drafting::{Mark, Marked},
    drawings::{DrawingId, eye::Eye, shows::OtherLayers},
    editing::Then,
    faults,
    layout::{BUILT_IN, Layout, Panel, Rect, Side, TableTab, built_in, panel_id},
    overlays::{FoundKind, OverlayContent, Page, Popover},
    panels::browse::groups::TO_ROUTE,
    settings::{self, Unit},
    settings_window::SettingsPage,
    simulate::ResultKind,
    theme::Mode,
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    /// Whether a command means anything in this view.
    pub(crate) fn applies_here(&self, command: &Command) -> bool {
        match command.place {
            Place::Anywhere => true,
            Place::Board => self.view != View::Schematic && (!self.in_library_editor() || command.id == "measure"),
            Place::Footprint => self.in_footprint(),
            Place::Symbol => self.in_symbol(),
            Place::Schematic => self.sheet_active(),
            Place::Assembly => self.assembly.is_some() && self.view != View::Schematic,
            Place::ThreeD => {
                self.board_3d.shown && !matches!(self.view, View::Schematic | View::Footprint | View::Symbol)
            }
            Place::Routing | Place::Tuning => self.has_routing_keys() && self.why_not_route(command.id).is_none(),
        }
    }

    /// Whether running a command does something from here, if need be by going over to its view first. The steps of
    /// a job do nothing without the job.
    pub(crate) fn can_be_reached(&self, command: &Command) -> bool {
        let is_step = matches!(
            command.place,
            Place::Routing | Place::Tuning | Place::Assembly | Place::Footprint | Place::Symbol
        );
        self.has_command(command.id) && (!is_step || self.applies_here(command))
    }

    /// Whether the drawing of the board, or of the footprint in its editor, is the 3D one.
    pub(crate) fn is_in_3d(&self) -> bool {
        match self.in_footprint() {
            true => self.is_body_shown(),
            false => self.split_in_3d,
        }
    }

    pub(crate) fn is_available(&self, id: &str) -> bool {
        self.has_command(id)
            && index(id).is_some_and(|i| COMMANDS[i].ready)
            && self.why_not(id).is_none()
            && match id {
                "csv" => self.settings.layout.dock.is_some(),
                "assemble" => self.design.has_board,
                "tickline" | "nextline" | "prevline" => self.assembly.is_some(),
                "recent" => !self.settings.recent.is_empty(),
                "similar" => matches!(
                    self.selection,
                    Selection::Parts(_) | Selection::Tracks(_) | Selection::Vias(_)
                ),
                "toroute" | "onlayer" | "needs" | "layoutfinish" => self.design.has_board,
                "all" => self.design.has_board || self.can_draft(),
                "copper" => self.has_copper(),
                "partname" => !self.selected_parts().is_empty(),
                "wholenet" => self.selected_net().is_some_and(|net| net != NetId::NONE),
                "drc" => self.can_check(Set::Board),
                "erc" => self.can_check(Set::Schematic),
                "nextfound" | "prevfound" => self.has_findings(),
                "stopchecks" => Set::ALL.iter().any(|set| self.checks.of(*set).is_running()),
                "dnp" | "nobom" | "nopos" | "noboard" => {
                    Mark::of_command(id).is_some_and(|mark| self.has_mark(mark) != Marked::Nothing)
                }
                "stoprefill" => self.will_refill(),
                "upsheet" => self.parent_sheet().is_some(),
                _ => true,
            }
    }

    /// What to say about a button for a command, with why it cannot be used if it cannot.
    pub(crate) fn about_command(&self, id: &str, name: &str) -> String {
        match self.why_not(id) {
            _ if self.is_available(id) => name.to_owned(),
            Some(why) => format!("{name}. {why}"),
            None => format!("{name}, not available yet"),
        }
    }

    pub(crate) fn is_ticked(&self, id: &str) -> bool {
        let layout = &self.settings.layout;
        let sim = |s| self.view == View::Simulate && self.result_kind == s;
        let panel = |id: &str| Panel::ALL.into_iter().find(|p| panel_id(*p) == id);
        match id {
            "vsch" => self.view == View::Schematic,
            "vsplit" => self.view == View::Split && !layout.twin,
            "vtwin" => self.view == View::Split && layout.twin,
            "vboard" => self.view == View::Board,
            "d2" => !self.is_in_3d(),
            "d3" => self.is_in_3d(),
            "ortho" => !self.board_3d.options.flat,
            "bodies" => self.board_3d.options.parts,
            "autorefill" => self.settings.refill,
            "follow" => !self.settings.routing.leave_tracks,
            "walk" | "push" | "stopat" | "mark" => self.is_routing_choice(id),
            "letters" => self.settings.kicad_letters,
            "assemble" => self.assembly.is_some(),
            "lall" | "ldim" | "lgrey" | "lmono" | "lonly" => {
                OtherLayers::of_command(id) == Some(self.board_shows.others)
            }
            "seethrough" => self.settings.seeing.through,
            "partname" => self.names_show(&self.selected_parts()) == Some(true),
            "symbols-drawn" => self.settings.symbol_style == SymbolStyle::AsDrawn,
            "symbols-european" => self.settings.symbol_style == SymbolStyle::European,
            "symbols-us" => self.settings.symbol_style == SymbolStyle::American,
            "probe" => self.probes(),
            "simdrop" => sim(ResultKind::Drop),
            "simcurrent" => sim(ResultKind::Current),
            "simheat" => sim(ResultKind::Heat),
            "simsig" => sim(ResultKind::Signals),
            "simground" => sim(ResultKind::Ground),
            "simloops" => sim(ResultKind::Loops),
            "simdecoupling" => sim(ResultKind::Network),
            "simemissions" => sim(ResultKind::Emissions),
            "dnp" | "nobom" | "nopos" | "noboard" => {
                Mark::of_command(id).is_some_and(|mark| self.has_mark(mark) == Marked::Yes)
            }
            "sideleft" => self.shows_side(Side::Left),
            "sideright" => self.shows_side(Side::Right),
            "sidebottom" => self.shows_side(Side::Bottom),
            _ => id
                .strip_prefix("panel-")
                .and_then(panel)
                .is_some_and(|p| layout.is_seen(p)),
        }
    }

    pub(crate) fn run(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = index(id).map(|i| &COMMANDS[i]) else {
            return;
        };
        if !self.has_command(id) {
            return;
        }
        self.held = None;
        if self.run_on_footprint(id, window, cx) || self.run_on_symbol(id, window, cx) {
            return;
        }
        if matches!(id, "undo" | "redo") && self.step_on_page(id, window, cx) {
            return;
        }
        self.close_overlays(window, cx);
        if !c.ready {
            self.flash(format!("{} isn't available yet.", c.title), cx);
            return;
        }
        // A step back while something is drawn takes back that, and nothing that is on the sheet already.
        if id == "undo" && self.outlines.is_busy() && self.take_back_corner(cx) {
            return;
        }
        if id == "undo" && self.sheet_active() && self.end_drawing(false, cx) {
            return;
        }
        if self.why_not_route(id).is_none() && self.run_routing(id, window, cx) {
            cx.notify();
            return;
        }
        // What is still on its way would land in the middle of the change.
        if self.edits(id) {
            self.put_back(cx);
        }
        // Files and versions are made of the user's own board, and not of what is only proposed.
        if matches!(id, "export" | "outputs" | "print" | "version" | "compare" | "assemble") {
            self.show_proposal(false, cx);
        }
        if let Some(why) = self.why_not(id) {
            self.flash(why, cx);
            return;
        }
        // What was said of the last step may not hold any more.
        if matches!(id, "undo" | "redo") {
            self.toast = None;
            self.say_nothing_of_net();
        }
        if self.run_edit(id, cx) {
            cx.notify();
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
        if self.run_find_text(id, window, cx) || self.run_copper_job(id, window, cx) {
            return cx.notify();
        }
        match id {
            "vsch" => self.set_view(View::Schematic, cx),
            "vsplit" | "vtwin" => {
                self.settings.layout.twin = id == "vtwin";
                self.set_view(View::Split, cx);
                self.save_settings_soon(cx);
            }
            "vboard" => self.set_view(View::Board, cx),
            "d2" => self.split_in_3d = false,
            "d3" => {
                self.put_back(cx);
                self.split_in_3d = true;
                if self.view == View::Schematic || (self.view == View::Split && self.settings.layout.twin) {
                    self.set_view(View::Board, cx);
                }
            }
            "fit" => match self.active_drawing() {
                DrawingId::Solid => self.update_board_3d(cx, |s| s.eye.fit()),
                on => self.move_view(on, cx, Eye::fit),
            },
            "see-top" | "see-turned" | "see-bottom" | "see-iso" | "ortho" | "bodies" => self.run_board_3d(id, cx),
            "centre" => self.centre_on_pointer(cx),
            "flip" => self.turn_board_over(cx),
            "upsheet" => {
                if let Some(up) = self.parent_sheet() {
                    self.set_sheet(up, cx);
                }
            }
            "others" => self.board_shows.others = self.board_shows.others.next(),
            "lall" | "ldim" | "lgrey" | "lmono" | "lonly" => {
                self.board_shows.others = OtherLayers::of_command(id).unwrap_or(self.board_shows.others);
            }
            "seethrough" => self.see(cx, |seeing| seeing.through = !seeing.through),
            "partname" => self.turn_names(&self.selected_parts(), cx),
            "netcolours" => self.cycle_net_colours(cx),
            "dimmore" => self.board_shows.dim_by(-0.1),
            "dimless" => self.board_shows.dim_by(0.1),
            "grid" => {
                let at = self.pointer.position;
                let at = Rect::new(at.x.into(), at.y.into(), 0., 0.);
                let list = OverlayContent::Menu(self.grid_lines(at), None);
                self.open_overlay(list, at, window, cx);
            }
            "gridsize" => self.open_popover(Popover::Grid, None, window, cx),
            "gridfiner" | "gridcoarser" => self.step_grid(id == "gridcoarser", cx),
            "resetgrid" | "resetdrill" => self.reset_origin(id, cx),
            "variants" => {
                let at = self.pointer.position;
                let at = Rect::new(at.x.into(), at.y.into(), 0., 0.);
                let list = OverlayContent::Menu(self.variant_lines(), None);
                self.open_overlay(list, at, window, cx);
            }
            "down" => self.step_layer(1, cx),
            "up" => self.step_layer(-1, cx),
            "similar" => self.select_similar(cx),
            "all" => self.select_all(cx),
            "onlayer" => self.select_on_layer(cx),
            "none" => self.select(Selection::Nothing, true, cx),
            "copper" if self.has_copper() => self.select_copper(cx),
            "copper" => self.flash("Select a net, track or via first.", cx),
            "wholenet" => match self.selected_net().filter(|net| *net != NetId::NONE) {
                Some(net) => self.select(Selection::Net(net), false, cx),
                None => self.flash("Select something on one net first.", cx),
            },
            "props" => self.change_layout(cx, |l| l.show(Panel::Props, true)),
            "circuit" => {
                self.change_layout(cx, |l| l.show(Panel::Simulation, true));
                self.show_circuit(true, cx);
            }
            "probe" => self.switch_probe(window, cx),
            "find" | "findboard" => self.open_palette(None, window, cx),
            "jumppart" => self.open_palette(Some(FoundKind::Part), window, cx),
            "jumpnet" => self.open_palette(Some(FoundKind::Net), window, cx),
            "viewopts" => self.open_popover(Popover::View, None, window, cx),
            "filter" => self.open_popover(Popover::Filter, None, window, cx),
            "layout" => self.open_popover(Popover::Customise(Page::Layout), None, window, cx),
            "settings" => self.open_settings(None, window, cx),
            "looks" => self.open_settings(Some(SettingsPage::Appearance), window, cx),
            "layercolours" => self.open_popover(Popover::LayerColours, None, window, cx),
            "toolbar" => self.open_popover(Popover::Customise(Page::Toolbar), None, window, cx),
            "keys" => self.open_settings(Some(SettingsPage::Shortcuts), window, cx),
            "part" => self.open_parts(false, window, cx),
            "symbol" => self.open_parts(true, window, cx),
            "library" => self.open_parts(self.sheet_active(), window, cx),
            "update" => self.review_update(window, cx),
            "back" => self.review_back(window, cx),
            "export" | "outputs" => self.open_export(window, cx),
            "print" => self.print(cx),
            "pastemany" => self.ask_for_array(window, cx),
            "picture" => self.ask_for_picture(window, cx),
            "table" => self.carry_table(cx),
            "dxf" => self.ask_for_dxf(window, cx),
            "compare" => self.ask_what_to_compare(window, cx),
            "version" => self.ask_for_version(None, window, cx),
            "ask" => self.open_assistant(window, cx),
            "autoplace" => self.ask_to_autoplace(window, cx),
            "silkscreen" => self.ask_to_mark_up(window, cx),
            "auto" => self.ask_to_autoroute(window, cx),
            "unroute" => self.ask_to_unroute(window, cx),
            "replicate" => self.ask_to_repeat(window, cx),
            "layoutblock" | "placeblock" => self.list_the_blocks(id == "layoutblock", window, cx),
            "saveblock" => self.ask_to_save_block(window, cx),
            "fanout" => self.ask_to_fan_out(window, cx),
            "power" => self.open_power_menu(None, window, cx),
            "dnp" | "nobom" | "nopos" | "noboard" => {
                if let Some(mark) = Mark::of_command(id) {
                    self.toggle_mark(mark, cx);
                }
            }
            "annotate" => self.open_popover(Popover::Numbering, None, window, cx),
            "about" => self.open_overlay(OverlayContent::About, Rect::default(), window, cx),
            "newrelease" => self.show_release(window, cx),
            "report" => {
                if let Some(report) = settings::faults().and_then(|folder| faults::newest(&folder)) {
                    cx.reveal_path(&report);
                }
                cx.open_url(faults::TELL_US);
            }
            "recent" => self.open_recent(window, cx),
            "drc" | "erc" => {
                let set = if id == "drc" { Set::Board } else { Set::Schematic };
                self.run_checks(set, cx);
                self.show_table(set.tab(), window, cx);
            }
            "nextfound" => self.step_finding(true, cx),
            "prevfound" => self.step_finding(false, cx),
            "stopchecks" => self.stop_checks(cx),
            "autorefill" => self.switch_refilling(cx),
            "follow" => self.switch_following(cx),
            "stoprefill" => self.stop_refilling(cx),
            "nets" => {
                self.tables.only = None;
                self.show_table(TableTab::Nets, window, cx);
            }
            "toroute" => self.show_only_nets(TO_ROUTE, window, cx),
            "frameblock" => self.ask_for_block(window, cx),
            "titleblock" => self.open_title_block(cx),
            "setup" => self.open_setup(None, window, cx),
            "stack" => self.open_setup(Some(SetupPage::Stack), window, cx),
            "rules" => self.show_rules(cx),
            "classes" => self.open_setup(Some(SetupPage::Classes), window, cx),
            "crosstalk" => self.open_setup(Some(SetupPage::Signals), window, cx),
            "parts" | "bom" => {
                self.tables.grouped = id == "bom";
                self.show_table(TableTab::Parts, window, cx);
            }
            "datasheet" => self.open_datasheet(window, cx),
            "adddatasheet" => self.add_datasheet(window, cx),
            "nodatasheet" => self.list_missing_datasheets(window, cx),
            "bomcheck" => self.list_doubts(window, cx),
            "bomcolumns" => {
                self.run("bom", window, cx);
                self.open_columns(None, window, cx);
            }
            "assemble" => self.build_by_hand(window, cx),
            "tickline" => self.tick_selected(cx),
            "nextline" => self.step_line(true, cx),
            "prevline" => self.step_line(false, cx),
            "tracks" => self.show_table(TableTab::Tracks, window, cx),
            "vias" => self.show_table(TableTab::Vias, window, cx),
            "areas" => self.show_table(TableTab::Areas, window, cx),
            "holes" => self.show_table(TableTab::Holes, window, cx),
            "needs" => self.show_table(TableTab::Needs, window, cx),
            "layoutfinish" => self.show_table(TableTab::Finish, window, cx),
            "addneed" => self.ask_for_layout_need(None, window, cx),
            "csv" => self.save_table(window, cx),
            "image" => self.save_picture(window, cx),
            "simdrop" => sim(self, ResultKind::Drop, cx),
            "simcurrent" => sim(self, ResultKind::Current, cx),
            "simheat" => sim(self, ResultKind::Heat, cx),
            "simsig" => sim(self, ResultKind::Signals, cx),
            "simground" => sim(self, ResultKind::Ground, cx),
            "simloops" => sim(self, ResultKind::Loops, cx),
            "simdecoupling" => sim(self, ResultKind::Network, cx),
            "simemissions" => sim(self, ResultKind::Emissions, cx),
            "units" => {
                self.settings.unit = if self.unit() == Unit::Mm { Unit::Mil } else { Unit::Mm };
                self.sheet_style_changed(cx);
            }
            "letters" => self.switch_lettering(cx),
            "symbols-drawn" => self.set_symbol_style(SymbolStyle::AsDrawn, cx),
            "symbols-european" => self.set_symbol_style(SymbolStyle::European, cx),
            "symbols-us" => self.set_symbol_style(SymbolStyle::American, cx),
            "bare" => self.change_layout(cx, Layout::bare),
            "sideleft" => self.toggle_side(Side::Left, window, cx),
            "sideright" => self.toggle_side(Side::Right, window, cx),
            "sidebottom" => self.toggle_side(Side::Bottom, window, cx),
            "theme" => {
                let is_dark = self.settings.looks.mode == Mode::Dark;
                self.set_mode_of_window(if is_dark { Mode::Light } else { Mode::Dark }, cx);
            }
            "new" => self.leave(Then::New, window, cx),
            "open" => self.ask_for_file(window, cx),
            "save" => self.save(Then::Nothing, window, cx),
            "saveas" => self.save_project_as(true, window, cx),
            "savecopy" => self.save_project_as(false, window, cx),
            "quit" => self.leave(Then::Quit, window, cx),
            _ => {
                if let Some(name) = id.strip_prefix("lay-").filter(|n| BUILT_IN.contains(n)) {
                    self.use_layout(built_in(name), cx);
                } else if let Some(p) = Panel::ALL
                    .into_iter()
                    .find(|p| id.strip_prefix("panel-") == Some(panel_id(*p)))
                {
                    self.toggle_panel(p, window, cx);
                } else {
                    self.take_tool(id, window, cx);
                }
            }
        }
        cx.notify();
    }
}
