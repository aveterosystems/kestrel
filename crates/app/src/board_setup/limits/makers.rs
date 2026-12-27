//! Taking the published limits of a board maker, from the same list as the assistant.

use ecad_edit::{MAKER_LIMITS, MakerLimits};
use ecad_model::Limit;
use gpui::{Context, InteractiveElement, IntoElement};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{button, opens},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn makers_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = button("makers", "Board makers", &self.theme).debug_selector(|| "makers".into());
        opens(button, cx, |this, at, window, cx| {
            let lines = this.lines_of_makers();
            this.open_overlay(OverlayContent::Menu(lines, None), at, window, cx);
        })
    }

    /// Each with its least clearance, track and hole for a board like this one.
    fn lines_of_makers(&self) -> Vec<Option<MenuLine>> {
        let board = &self.design.board;
        let whose = MakerLimits::on(board).filter(|(_, others)| others.is_empty());
        let suited = MakerLimits::for_board(board);
        let head = format!("{} copper layers, {}", board.copper().count(), self.unit().name());
        let mut lines = vec![Some(MenuLine::head(head))];
        for maker in &suited {
            let limits = maker.limits();
            let figures = [Limit::Clearance, Limit::TrackWidth, Limit::Hole].map(|limit| {
                let length = limit.of(&limits).unwrap_or(0);
                format!("{} {}", limit.title().to_lowercase(), self.unit().short(length as f64))
            });
            let take = move |this: &mut Self, _: &mut _, cx: &mut Context<Self>| {
                if let Err(why) = this.take_limits(limits.clone(), cx) {
                    this.flash(why, cx);
                }
            };
            let is_on = whose.as_ref().is_some_and(|(on, _)| on == maker);
            let words = format!("{}, {}", maker.name, figures.join(", "));
            lines.push(Some(MenuLine::new(words, take).on(is_on)));
        }
        let mut others: Vec<&str> = MAKER_LIMITS.iter().map(|one| one.maker).collect();
        others.dedup();
        others.retain(|name| suited.iter().all(|one| one.maker != *name));
        let none = |name| {
            Some(MenuLine::cannot(format!(
                "{name}. No limits for these layers and copper"
            )))
        };
        lines.extend(others.into_iter().map(none));
        lines
    }
}
