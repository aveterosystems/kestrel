//! Adding teardrops to pads and vias, or removing them, on the selection or on the whole board.

use ecad_actions::Action;
use ecad_model::TeardropSetup;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::boxes::Figure,
    widgets::{button, heading, main_button, tick},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn teardrops_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let setup = self.teardrop_setup();
        let theme = self.theme.clone();
        let on = |id: &'static str, name: &'static str, value: bool, change: fn(&mut TeardropSetup)| {
            tick(id, name, value, &theme).on_click(cx.listener(move |this, _, _, cx| {
                let mut setup = this.teardrop_setup();
                change(&mut setup);
                this.copper_jobs.teardrops = Some(setup);
                cx.notify();
            }))
        };
        let ticks = [
            on("tearvias", "Vias", setup.vias, |s| s.vias = !s.vias),
            on("tearholes", "Through-hole pads", setup.through_pads, |s| {
                s.through_pads = !s.through_pads
            }),
            on("tearsurface", "Surface pads", setup.surface_pads, |s| {
                s.surface_pads = !s.surface_pads
            }),
            on("tearcurved", "Curved sides", setup.round.curved, |s| {
                s.round.curved = !s.round.curved;
                s.rect.curved = s.round.curved;
            }),
        ];
        let scope = if self.selected_on_board().is_empty() {
            "Whole board"
        } else {
            "Selection only"
        };
        let add = main_button("addtears", "Add teardrops", &theme)
            .debug_selector(|| "addtears".into())
            .w_full()
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.change_teardrops(true, cx);
            }));
        let remove = button("removetears", "Remove teardrops", &theme)
            .debug_selector(|| "removetears".into())
            .w_full()
            .mt(px(6.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.change_teardrops(false, cx);
            }));
        let note = div().mt(px(8.)).text_size(px(12.)).text_color(theme.ink3);
        vec![
            heading("Teardrops").into_any_element(),
            div().children(ticks).into_any_element(),
            div()
                .mt(px(8.))
                .child(self.figure_boxes(&[Figure::TeardropLength, Figure::TeardropLongest], window, cx))
                .into_any_element(),
            div()
                .mt(px(8.))
                .child(self.figure_boxes(&[Figure::TeardropWidth, Figure::TeardropWidest], window, cx))
                .into_any_element(),
            note.child(scope).into_any_element(),
            div().mt(px(10.)).child(add).child(remove).into_any_element(),
        ]
    }

    fn change_teardrops(&mut self, adding: bool, cx: &mut Context<Self>) {
        let on = Some(self.selected_on_board()).filter(|chosen| !chosen.is_empty());
        let setup = self.teardrop_setup();
        let action = match adding {
            true => Action::AddTeardrops { on, setup },
            false => Action::RemoveTeardrops { on },
        };
        self.act(action, cx);
    }
}
