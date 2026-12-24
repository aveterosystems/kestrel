//! Whether a command can be used now, whether it is ticked, and what it does.

use gpui::{Context, Window};

use crate::{
    commands::{COMMANDS, Command, Place, index},
    drawings::{On, eye::Eye, shows::Others},
    layout::{BUILT_IN, Dock, Layout, Panel, Rect, Side, built_in},
    overlays::{Kind, Pop, What},
    settings::Unit,
    simulate::Sim,
    theme::Mode,
    workspace::{Pick, View, Workspace, panel_id},
};

impl Workspace {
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
}
