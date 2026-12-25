//! Which letters the sheets are drawn with: those of the program, or KiCad's own.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_render::Lettering;
use gpui::{AnyElement, Context, IntoElement, prelude::*};

use crate::{
    design::Design,
    widgets::{heading, tick},
    workspace::Workspace,
};

impl Workspace {
    /// What the user chose. No design and none of its files know of it.
    pub(crate) fn lettering(&self) -> Lettering {
        if self.settings.kicad_letters {
            Lettering::KiCad
        } else {
            Lettering::Plex
        }
    }

    pub(crate) fn switch_lettering(&mut self, cx: &mut Context<Self>) {
        self.settings.kicad_letters = !self.settings.kicad_letters;
        self.save_settings_soon(cx);
        self.follow_lettering(cx);
        cx.notify();
    }

    /// Draws the sheets again if they are not in the letters the user chose. Until they are here the old ones stay.
    pub(crate) fn follow_lettering(&mut self, cx: &mut Context<Self>) {
        let lettering = self.lettering();
        if self.design.lettering != lettering {
            // Whatever is drawn anew from now on has them already.
            self.design = Arc::new(Design {
                lettering,
                ..(*self.design).clone()
            });
        }
        // While the nets are worked out after an edit, the sheets are drawn anew with them, and then this is asked again.
        if self.design.is_lettered() || self.drafting.is_behind() {
            return;
        }
        let design = self.design.clone();
        let work = {
            let design = design.clone();
            move || design.draw_sheets()
        };
        let drawn = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        cx.spawn(async move |this, cx| {
            let drawn = drawn.await;
            let _ = this.update(cx, |this, cx| {
                let Ok(sheets) = drawn else {
                    this.flash(
                        "The sheets could not be drawn again, because of a fault in this program.",
                        cx,
                    );
                    return;
                };
                let now = &this.design;
                let is_same = Arc::ptr_eq(&now.schematic, &design.schematic) && Arc::ptr_eq(&now.nets, &design.nets);
                if !is_same || now.lettering != design.lettering {
                    return this.follow_lettering(cx);
                }
                this.design = Arc::new(Design {
                    sheets,
                    ..(**now).clone()
                });
                this.show_draft(cx);
                this.light_sheet(None, cx);
            });
        })
        .detach();
    }

    /// The switch for it, with what it is about.
    pub(crate) fn lettering_switch(&self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        [
            heading("Schematics").into_any_element(),
            tick("letters", "KiCad's lettering", self.settings.kicad_letters, &self.theme)
                .on_click(cx.listener(|this, _, _, cx| this.switch_lettering(cx)))
                .into_any_element(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::Point;
    use gpui::{Entity, TestAppContext, VisualTestContext};

    use super::*;
    use crate::{drawings::DrawingId, workspace::tests::open};

    fn run(view: &Entity<Workspace>, cx: &mut VisualTestContext, command: &'static str) {
        view.update_in(cx, |this, window, cx| this.run(command, window, cx));
        cx.run_until_parked();
    }

    fn all_are(this: &Workspace, lettering: Lettering) -> bool {
        this.design.lettering == lettering && this.design.is_lettered()
    }

    #[gpui::test]
    fn every_sheet_goes_over_at_once_and_nothing_else_changes(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        let place = Point::mm(40., 60.);
        let (schematic, nets, plex) = view.read_with(cx, |this, _| {
            let design = &this.design;
            (design.schematic.clone(), design.nets.clone(), design.sheets.clone())
        });
        // Where a place on the sheet is on the canvas, in the next picture.
        let seen = |cx: &mut VisualTestContext, factor: f64| {
            view.update(cx, |this, cx| {
                this.move_view(DrawingId::Sheet, cx, |eye| {
                    eye.still = true;
                    eye.next([800, 600], 1.);
                    if factor != 1. {
                        eye.zoom_at([200., 100.], factor);
                    }
                    eye.next([800, 600], 1.);
                });
                this.eye_of(DrawingId::Sheet, cx).unwrap().on_canvas(place)
            })
        };
        let before = seen(cx, 3.);
        for lettering in [Lettering::KiCad, Lettering::Plex, Lettering::KiCad] {
            run(&view, cx, "letters");
            assert_eq!(seen(cx, 1.), before);
            view.read_with(cx, |this, cx| {
                assert!(all_are(this, lettering));
                assert_eq!(this.is_ticked("letters"), lettering == Lettering::KiCad);
                let design = &this.design;
                assert!(Arc::ptr_eq(&design.schematic, &schematic) && Arc::ptr_eq(&design.nets, &nets));
                assert!(!this.drafting.is_unsaved());
                // The canvas has the very sheet that clicks are looked up in.
                let drawer = this.sheet_canvas.read(cx).drawer();
                assert!(Arc::ptr_eq(drawer.scene().unwrap(), this.sheet_scene().unwrap()));
            });
        }
        let changed = view.read_with(cx, |this, _| {
            let pairs = this.design.sheets.iter().flatten().zip(plex.iter().flatten());
            pairs.filter(|(new, old)| new.counts() != old.counts()).count()
        });
        assert_eq!(changed, plex.len());
        // Whatever is opened later has them too.
        view.update(cx, |this, cx| this.set_design(crate::example::design(), None, cx));
        cx.run_until_parked();
        view.read_with(cx, |this, _| assert!(all_are(this, Lettering::KiCad)));
    }

    #[gpui::test]
    fn an_edit_and_its_undo_keep_the_letters(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        run(&view, cx, "vsch");
        run(&view, cx, "all");
        // The switch comes while the nets are still being worked out for the edit, and once more after that.
        view.update_in(cx, |this, window, cx| {
            this.run("rotate", window, cx);
            assert!(this.drafting.is_behind());
            this.run("letters", window, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(all_are(this, Lettering::KiCad) && this.drafting.is_unsaved())
        });
        view.update_in(cx, |this, window, cx| {
            this.run("letters", window, cx);
            this.run("undo", window, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(all_are(this, Lettering::Plex) && !this.drafting.is_unsaved())
        });
    }
}
