//! The chooser of the variant, at the foot of the window, and what choosing one does.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_render::{Scene, SheetStyle};
use gpui::{AppContext, Context, Div, Stateful, Styled, px};

use crate::{
    design::Design,
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens},
    workspace::Workspace,
};

/// What the chooser says when no variant is chosen.
pub(crate) const AS_DRAWN: &str = "As drawn";

impl Workspace {
    /// The chooser, which opens the list of variants.
    pub(crate) fn variant_chooser(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let shown = self.design.variant().unwrap_or(AS_DRAWN).to_owned();
        opens(
            chooser("variant", "Variant", shown, &self.theme).h(px(24.)),
            cx,
            |this, at, window, cx| {
                this.open_overlay(OverlayContent::Menu(this.variant_lines(), None), at, window, cx);
            },
        )
    }

    /// A line for the design as drawn, one for each variant, and one to make another.
    pub(crate) fn variant_lines(&self) -> Vec<Option<MenuLine>> {
        let now = self.design.variant();
        let line = |name: Option<Arc<str>>| {
            let on = name.as_deref() == now;
            let shown = name.as_deref().unwrap_or(AS_DRAWN).to_owned();
            Some(MenuLine::new(shown, move |this, _, cx| this.choose_variant(name.clone(), cx)).on(on))
        };
        let names = self.design.board.variants.list.iter().map(|v| Some(v.name.clone()));
        let mut lines: Vec<_> = std::iter::once(None).chain(names).map(line).collect();
        lines.push(None);
        lines.push(Some(MenuLine::new("New variant", |this, _, cx| this.new_variant(cx))));
        lines
    }

    /// Shows and makes the design as `variant` builds it. The sheets and the board are drawn again away from here,
    /// and until then the old drawings stay.
    pub(crate) fn choose_variant(&mut self, variant: Option<Arc<str>>, cx: &mut Context<Self>) {
        if self.design.variant() == variant.as_deref() {
            return;
        }
        self.design = Arc::new(Design {
            sheet_style: SheetStyle {
                variant,
                ..self.design.sheet_style.clone()
            },
            ..(*self.design).clone()
        });
        self.follow_sheet_style(cx);
        self.draw_variant(cx);
        cx.notify();
    }

    /// Draws the board again as the variant builds it.
    pub(crate) fn draw_variant(&mut self, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let asked = (self.edition, self.editing.revision, design.sheet_style.variant.clone());
        let work = move || Arc::new(Scene::build(&design.fitted(&design.board)));
        let drawn = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        cx.spawn(async move |this, cx| {
            let drawn = drawn.await;
            let _ = this.update(cx, |this, cx| {
                let now = (
                    this.edition,
                    this.editing.revision,
                    this.design.sheet_style.variant.clone(),
                );
                match drawn {
                    Ok(scene) if now == asked => {
                        this.design = Arc::new(Design {
                            scene,
                            ..(*this.design).clone()
                        });
                        this.board_replaced(cx);
                    }
                    Ok(_) => {}
                    Err(_) => this.flash(
                        "The board could not be drawn again, because of a fault in this program.",
                        cx,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
