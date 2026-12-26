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
            flags: self.flags_on(DrawingId::Sheet),
            marks: boxed
                .map(|(area, touching)| Mark::Box { area, touching })
                .into_iter()
                .chain(self.chosen_marks(DrawingId::Sheet))
                .chain(self.comparison_sheet_marks())
                .chain(self.tool_marks(cx))
                .collect(),
        }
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

    /// The selected net under its name in the schematic, or whatever wires and buses are selected there.
    pub(super) fn lit_items_on_sheet(&self) -> Vec<Net> {
        let design = &self.design;
        match &self.selection {
            Selection::Drawn(_) if self.drafting.is_behind() => vec![],
            Selection::Drawn(l) if self.selected_net().is_some() || l.len() == 1 => {
                let on = l.iter().filter_map(|&(at, i)| design.nets.net(at as usize, i));
                on.flat_map(|n| std::iter::once(n).chain(design.nets.members(n).iter().copied()))
                    .collect()
            }
            _ => {
                let names = self
                    .lit_nets()
                    .into_iter()
                    .filter_map(|n| design.board.nets.get(n.0 as usize));
                names.filter_map(|n| design.nets.named(&n.name)).collect()
            }
        }
    }

    pub(crate) fn light_sheet(&self, from: Option<Point>, cx: &mut Context<Self>) {
        let nets = self.lit_items_on_sheet();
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
