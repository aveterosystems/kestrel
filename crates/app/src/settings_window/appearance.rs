//! Dark or light, the scheme, and the colours of the board.

use gpui::{Context, IntoElement, Window, div, prelude::*, px};

use super::{Group, Row, rows::Of};
use crate::{
    figures::{self, SmallWindow},
    settings::Settings,
    theme::Mode,
    widgets::{Seg, choice, quiet, seg},
    workspace::Workspace,
};

/// What the colours of the board are found by.
const LAYER_WORDS: &str =
    "copper silkscreen courtyards outlines mask paste board edge pads vias holes background calm standard dark";

impl Workspace {
    pub(super) fn appearance_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let looks = &self.settings.looks;
        let on = match (looks.follows_system, looks.mode) {
            (true, _) => 0,
            (false, Mode::Dark) => 1,
            (false, Mode::Light) => 2,
        };
        let names = ["System", "Dark", "Light"].map(choice).into();
        let set = |this: &mut Self, i: usize, window: &mut Window, cx: &mut Context<Self>| match i {
            0 => this.follow_system_mode(true, window, cx),
            1 => this.set_mode_of_window(Mode::Dark, cx),
            _ => this.set_mode_of_window(Mode::Light, cx),
        };
        let mode = seg("mode", Seg::Plain, names, Some(on), &self.theme, cx, set);
        let mut scheme = vec![
            Row::new("Mode", mode).found_by("System Dark Light theme"),
            Row::new("Scheme", self.schemes(cx)).found_by("theme colours"),
        ];
        let own = self.own_scheme(cx);
        scheme.extend(
            own.into_iter()
                .map(|row| Row::whole("Tint Strength Accent colour", row)),
        );
        let motion = self.switch_row(
            "Less motion",
            Of {
                now: self.settings.less_motion,
                usual: Settings::default().less_motion,
                set: |this, less, cx| {
                    this.settings.less_motion = less;
                    cx.set_reduce_motion(less);
                    this.keep_setting(cx);
                },
            },
            cx,
        );
        let mut layers = self.layer_colours(4, cx);
        if self.settings.looks.has_own_colours() {
            let reset = quiet("reset", "Reset layer colours", false, &self.theme)
                .on_click(cx.listener(|this, _, _, cx| this.restyle(cx, |looks| looks.reset_colours())));
            // Its words begin where the swatches do.
            layers.push(div().flex().mt(px(4.)).ml(px(-9.)).child(reset).into_any_element());
        }
        let layers = layers.into_iter().map(|row| Row::whole(LAYER_WORDS, row));
        let inks = self.inks();
        let theme = figures::window(&inks, SmallWindow::default());
        let less = self.settings.less_motion;
        let mut groups = vec![
            Group::new("Theme", scheme).drawn(theme),
            Group::new("Motion", vec![motion.found_by("animation reduce")]).drawn(figures::motion(&inks, less)),
        ];
        let count = self.design.facts.copper.len();
        if count > 0 {
            let start = Row::new("Start from", self.ready_colours(Seg::Plain, cx)).found_by(LAYER_WORDS);
            let rows = [start].into_iter().chain(layers).collect();
            groups.push(Group::new("Layer colours", rows).drawn(figures::copper_layers(&inks, count)));
        }
        groups
    }
}
