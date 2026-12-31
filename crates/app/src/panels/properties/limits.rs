//! What the rules allow a width or a size to be, beneath the box it is typed in: a bar, the figures in words, and the
//! usual one to take with a click. It follows what is typed before that is entered.

use ecad_model::Nm;
use ecad_route::Widths;
use gpui::{AnyElement, Context, IntoElement, MouseButton, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::boxes::Figure,
    settings::Unit,
    widgets::{
        Marks, link, range_bar,
        rows::{INSET, NAME},
    },
    workspace::Workspace,
};

impl Workspace {
    /// A row for a figure of the selection, with what the rules allow for it once that is known.
    pub(super) fn limited_row(
        &mut self,
        figure: Figure,
        allowed: Option<Widths>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let row = self.figure_row(figure, window, cx);
        let now = self.length_typed(figure, cx);
        let limits = allowed.zip(now).map(|(allowed, now)| {
            let is_wrong = !allowed.allow(now);
            let words =
                div()
                    .when(is_wrong, |s| s.text_color(self.theme.err))
                    .child(in_words(&allowed, now, self.unit()));
            div()
                .debug_selector(move || format!("limits {}", figure.name()))
                .pl(px(NAME + INSET))
                .pt(px(5.))
                .pb(px(8.))
                .text_size(px(12.))
                .text_color(self.theme.ink3)
                .child(range_bar(marks(&allowed, now), &self.theme))
                .child(
                    div()
                        .flex()
                        // In a narrow panel the usual one goes beneath.
                        .flex_wrap()
                        .justify_between()
                        .gap_x(px(8.))
                        .mt(px(7.))
                        .child(words)
                        .child(self.usual_link(figure, &allowed, now, cx)),
                )
                .into_any_element()
        });
        [row].into_iter().chain(limits).collect()
    }

    /// The usual length, to take with a click unless the selection has it. The hole of a via can be too wide for its usual
    /// diameter, and then there is nothing to take either.
    fn usual_link(&self, figure: Figure, allowed: &Widths, now: Nm, cx: &mut Context<Self>) -> AnyElement {
        let usual = allowed.usual;
        let name = format!("Usual {}", self.unit().short(usual as f64));
        if usual == now || !allowed.allow(usual) {
            return div().flex_none().child(name).into_any_element();
        }
        link(("usual", figure as usize), name, &self.theme)
            .debug_selector(move || format!("usual {}", figure.name()))
            .flex_none()
            // A box that is typed in would otherwise be left, and what is in it entered as a step of its own.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| this.give_length(figure, usual, window, cx)))
            .into_any_element()
    }
}

/// Whether the rules set any least, which nothing at all is no wider than.
fn has_least(allowed: &Widths) -> bool {
    allowed.least > 1
}

/// What is allowed, or the limit that the figure as it is does not keep. The unit is in the row above.
fn in_words(allowed: &Widths, now: Nm, unit: Unit) -> String {
    let show = |length: Nm| unit.short(length as f64);
    match allowed.most {
        _ if now < allowed.least => format!("Min {}", show(allowed.least)),
        Some(most) if now > most => format!("Max {}", show(most)),
        Some(most) if has_least(allowed) => format!("{} to {}", show(allowed.least), show(most)),
        Some(most) => format!("Max {}", show(most)),
        None if has_least(allowed) => format!("Min {}", show(allowed.least)),
        None => "No limit set".to_owned(),
    }
}

/// Where everything stands on the bar. It ends at the most that is allowed, or with some room to spare where there is
/// no most, and always takes in the figure as it is.
fn marks(allowed: &Widths, now: Nm) -> Marks {
    let open = 2 * allowed.usual.max(allowed.least);
    let end = allowed.most.unwrap_or(open).max(now).max(1) as f32;
    let at = |length: Nm| length as f32 / end;
    Marks {
        least: if has_least(allowed) { at(allowed.least) } else { 0. },
        most: allowed.most.map_or(1., at),
        usual: at(allowed.usual),
        now: at(now),
        spread: None,
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::mm;

    use super::*;

    const fn allowed(least: Nm, usual: Nm, most: Option<Nm>) -> Widths {
        Widths { least, usual, most }
    }

    #[test]
    fn limits_are_said_as_far_as_there_are_any() {
        let say = |allowed: Widths, now: f64| in_words(&allowed, mm(now), Unit::Mm);
        let both = allowed(mm(0.25), mm(0.5), Some(mm(2.)));
        assert_eq!(say(both, 0.35), "0.25 to 2.0");
        assert_eq!(say(both, 0.25), "0.25 to 2.0");
        assert_eq!(say(both, 0.2), "Min 0.25");
        assert_eq!(say(both, 2.001), "Max 2.0");
        assert_eq!(say(allowed(mm(0.2), mm(0.2), None), 9.), "Min 0.2");
        assert_eq!(say(allowed(1, mm(0.2), Some(mm(1.))), 0.1), "Max 1.0");
        assert_eq!(say(allowed(1, mm(0.2), None), 0.1), "No limit set");
        assert_eq!(in_words(&both, mm(3.), Unit::Mil), "Max 78.7");
    }

    #[test]
    fn a_bar_takes_in_the_figure_wherever_it_stands() {
        let both = allowed(mm(0.25), mm(0.5), Some(mm(2.)));
        let wanted = Marks {
            least: 0.125,
            most: 1.,
            usual: 0.25,
            now: 0.175,
            spread: None,
        };
        assert_eq!(marks(&both, mm(0.35)), wanted);
        let over = marks(&both, mm(4.));
        assert_eq!((over.most, over.now), (0.5, 1.));
        let open = marks(&allowed(mm(0.2), mm(0.5), None), mm(0.25));
        assert_eq!((open.least, open.usual, open.now, open.most), (0.2, 0.5, 0.25, 1.));
        assert_eq!(marks(&allowed(1, mm(0.2), None), mm(0.1)).least, 0.);
    }
}
