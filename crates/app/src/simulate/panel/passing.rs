//! Playing what an edge does between the planes: the button, the time, and which two planes it is about.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    simulate::{
        panel::remark,
        signals::{SECONDS, Space, signal_name},
    },
    widgets::{button, chooser, icon_button, icons, link, opens, rows::pairs, slider},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn passing_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (signal, change) = self.change_to_play()?;
        let place = format!("{}{}", signal_name(&self.design, signal), self.near_part(change.at));
        let body = match self.simulation.lines.passing.as_ref().map(|p| &p.found) {
            None => {
                let play = button("play edge", "Play the edge", &self.theme)
                    .on_click(cx.listener(|this, _, _, cx| this.play_or_pause(cx)));
                let about =
                    format!("Shows on the board what the edge does between the planes at the layer change of {place}.");
                vec![div().flex().child(play).into_any_element(), remark(about, &self.theme)]
            }
            Some(None) => vec![remark("Working out the field…", &self.theme)],
            Some(Some(Err(why))) => vec![remark(format!("{}.", self.say_unknown(*why)), &self.theme)],
            Some(Some(Ok(all))) if all.is_empty() => vec![remark(
                "The current that comes back can stay on one plane here, so there is nothing between two.",
                &self.theme,
            )],
            Some(Some(Ok(_))) => self.player(cx),
        };
        Some(self.section("The edge between the planes", "", body, window, cx))
    }

    fn player(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(passing) = &self.simulation.lines.passing else {
            return vec![];
        };
        let (Some(space), Some(seconds)) = (passing.shown(), passing.seconds()) else {
            return vec![];
        };
        let (name, picture) = if passing.is_playing() {
            ("Pause", icons::PAUSE)
        } else {
            ("Play", icons::RUN)
        };
        let play = icon_button("play edge", name, picture, true, &self.theme)
            .on_click(cx.listener(|this, _, _, cx| this.play_or_pause(cx)));
        let time = slider(
            "moment",
            "Moment",
            passing.moment,
            false,
            &self.theme,
            cx,
            |this, v, _, cx| this.go_to_moment(v, cx),
        );
        let words = div()
            .flex_none()
            .w(px(56.))
            .text_right()
            .child(format!("{:+.0} ps", seconds * 1e12));
        let row = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(play)
            .child(time)
            .child(words);
        let close = link("close edge", "Take it off the board", &self.theme)
            .on_click(cx.listener(|this, _, _, cx| this.close_passing(cx)));
        let [from, to] = space.moving.span();
        let slower = (f64::from(SECONDS) / (to - from) / 1e9).round();
        let about = format!(
            "How far the upper plane is above the lower one, as a share of the signal's own step. It spreads until ground \
             vias hold it, and what gets past them is lost. 0 ps is when the middle of the edge reaches the via. Slowed \
             {slower} billion times. The planes are taken as whole, and right beside a hole it is the mean over the height between them."
        );
        vec![
            row.into_any_element(),
            pairs(&self.theme, vec![("Planes".into(), self.space_chooser(cx))]),
            remark(about, &self.theme),
            div().flex().child(close).into_any_element(),
        ]
    }

    /// Chooses the two planes from those that the signal goes through.
    fn space_chooser(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(passing) = &self.simulation.lines.passing else {
            return div().into_any_element();
        };
        let now = passing.space;
        let spaces = passing.found.iter().flatten().flatten();
        let name = |space: &Space| {
            let [upper, lower] = space.moving.layers.map(|l| self.design.layer_name(l));
            format!("{upper} and {lower}")
        };
        let all: Vec<String> = spaces.map(name).collect();
        let name = all.get(now).cloned().unwrap_or_default();
        if all.len() < 2 {
            return div().child(name).into_any_element();
        }
        let button = opens(
            chooser("planes", "Planes", name, &self.theme).h(px(21.)),
            cx,
            move |this, at, window, cx| {
                let line = |(i, name): (usize, &String)| {
                    Some(MenuLine::new(name.clone(), move |this, _, cx| this.show_space(i, cx)).on(i == now))
                };
                let list = all.iter().enumerate().map(line).collect();
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            },
        );
        div().flex().child(button).into_any_element()
    }
}
