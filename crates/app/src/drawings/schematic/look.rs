//! What is drawn of a sheet, in which colours, and what is lit.

use std::sync::Arc;

use ecad_model::Point;
use ecad_nets::{Item, Net};
use ecad_render::{Mark, SheetTheme};
use gpui::{AnyElement, App, Context, IntoElement};

use crate::{
    drawings::{DrawingId, Thing, card::colour, schematic::SheetLook},
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The schematic, filling its pane, with everything the pointer does on it.
    pub(crate) fn sheet_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.sheet_look(cx);
        let corners = self.pane_corners(0);
        let still = cx.reduce_motion();
        self.sheet_canvas.update(cx, |b, cx| {
            b.set_corners(corners);
            if b.drawer().look != look || b.drawer().eye.still != still {
                let b = b.change(cx);
                (b.look, b.eye.still) = (look, still);
            }
        });
        let failed = self.sheet_canvas.read(cx).drawer().loaded.failed().map(str::to_owned);
        self.drawing_view(
            DrawingId::Sheet,
            vec![self.sheet_canvas.clone().into_any_element()],
            failed,
            cx,
        )
    }

    fn sheet_look(&self, cx: &App) -> SheetLook {
        let boxed = self.drag_box(DrawingId::Sheet, cx);
        SheetLook {
            theme: Arc::new(self.sheet_theme()),
            selected: Arc::new(self.outlined_on_sheet()),
            hovered: match self.pointer.over {
                Some(Thing::Sheet(i)) => Some(i),
                _ => None,
            },
            traced: self.traced_on_sheet(),
            flags: self.flags_on(DrawingId::Sheet),
            faults: self.faults_on_sheet(),
            marks: boxed
                .map(|(area, touching)| Mark::Box { area, touching })
                .into_iter()
                .chain(self.chosen_marks(DrawingId::Sheet))
                .chain(self.comparison_sheet_marks())
                .chain(self.found_text_marks())
                .chain(self.proposal_sheet_marks())
                .chain(self.tool_marks(cx))
                .chain(self.sheet_shape_marks(cx))
                .collect(),
        }
    }

    /// The net of the wire, pin or label under the pointer. A part is not on a net, but a power symbol is.
    fn traced_on_sheet(&self) -> Option<Net> {
        let Some(Thing::Sheet(item)) = self.pointer.over else {
            return None;
        };
        let names_a_net = |i: u32| {
            let sheet = self.sheet_scene()?.sheet();
            sheet
                .library
                .get(sheet.symbols.get(i as usize)?.def?)
                .map(|def| def.power)
        };
        let is_on_one = match item {
            Item::Symbol(i) => names_a_net(i) == Some(true),
            // The probe takes the current of the pin, and not its net.
            Item::Pin(i, _) if self.probes() => names_a_net(i) == Some(true),
            Item::Wire(_) | Item::Pin(..) | Item::Label(_) | Item::SheetPin(..) => true,
            Item::Junction(_) | Item::BusEntry(_) => true,
            _ => false,
        };
        let is_wanted = self.settings.signs.traces_nets && is_on_one;
        self.sheet_scene().filter(|_| is_wanted)?.net(item)
    }

    pub(crate) fn sheet_theme(&self) -> SheetTheme {
        let theme = &self.theme;
        let usual = if theme.dark {
            SheetTheme::dark()
        } else {
            SheetTheme::light()
        };
        SheetTheme {
            ground: colour(theme.ground),
            grid: colour(theme.frame),
            ink: colour(theme.ink),
            quiet: colour(theme.ink2),
            zone: colour(theme.ink3),
            gold: colour(theme.gold),
            error: colour(theme.err),
            warning: colour(theme.warn),
            action: colour(theme.act),
            ..usual
        }
    }

    /// What is outlined on this sheet: what is carried, or else what is selected.
    fn outlined_on_sheet(&self) -> Vec<Item> {
        self.drafting.items_in_hand().unwrap_or_else(|| self.picked_symbols())
    }

    /// The selected net, under its name in the schematic. Wires that are selected there are marked and not lit.
    pub(super) fn lit_items_on_sheet(&self) -> Vec<Net> {
        if matches!(self.selection, Selection::Drawn(_)) {
            return vec![];
        }
        let design = &self.design;
        let nets = self.lit_nets().into_iter();
        let names = nets.filter_map(|n| design.board.nets.get(n.0 as usize));
        names.filter_map(|n| design.nets.named(&n.name)).collect()
    }

    pub(crate) fn light_sheet(&self, from: Option<Point>, cx: &mut Context<Self>) {
        self.light_on_sheet(self.lit_items_on_sheet(), from, cx);
    }

    /// Lights the bus that is selected and what it carries, or puts it out. A bus is no net of the board, so it can't
    /// be selected as one.
    pub(super) fn light_bus(&self, from: Point, on: bool, cx: &mut Context<Self>) {
        let Some((at, item)) = self.selected_wire().filter(|_| !self.drafting.is_behind()) else {
            return;
        };
        let nets = &self.design.nets;
        let is_bus = |bus: &Net| nets.groups_of(*bus).iter().any(|&n| nets.groups()[n as usize].bus);
        if let Some(bus) = nets.net(at as usize, item).filter(is_bus) {
            let lit = if on {
                [&[bus], nets.members(bus)].concat()
            } else {
                vec![]
            };
            self.light_on_sheet(lit, Some(from), cx);
        }
    }

    fn light_on_sheet(&self, nets: Vec<Net>, from: Option<Point>, cx: &mut Context<Self>) {
        let scene = self.sheet_scene().filter(|_| !nets.is_empty());
        let light = scene.map(|s| Arc::new(s.light(&nets, from)));
        self.update_sheet(cx, |b| b.light = light);
    }

    /// What is selected on this sheet.
    pub(super) fn picked_symbols(&self) -> Vec<Item> {
        let design = &self.design;
        match &self.selection {
            Selection::Parts(l) => l
                .iter()
                .filter_map(|&i| design.facts.symbols.get(design.board.footprints.get(i)?.reference()))
                .flatten()
                .filter(|s| s.0 == self.sheet)
                .map(|s| Item::Symbol(s.1))
                .collect(),
            Selection::Drawn(l) => l.iter().filter(|i| i.0 as usize == self.sheet).map(|i| i.1).collect(),
            Selection::Nothing => self.chosen_symbols(),
            _ => vec![],
        }
    }
}
