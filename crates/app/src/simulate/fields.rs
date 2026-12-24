//! The boxes figures are typed in.

use gpui::{Context, Div, SharedString, Styled, Window, prelude::*, px};
use gpui_base::input::{InputEvent, InputState};

use crate::{
    simulate::{
        Figure,
        figures::{demand, figure},
    },
    widgets::field,
    workspace::Workspace,
};

impl Workspace {
    /// A box to type a figure in, made when it is first shown.
    pub(super) fn figure_field(
        &mut self,
        what: Figure,
        name: impl Into<SharedString>,
        value: impl FnOnce(&Self) -> String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.simulation.fields.contains_key(&what) {
            let value = value(self);
            let name = name.into();
            let made = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder("–");
                s.set_accessibility(
                    gpui_base::input::InputAccessibility::new(Some(gpui::Role::TextInput)).with_label(Some(name)),
                );
                s.set_value(value, window, cx);
                s
            });
            cx.subscribe_in(&made, window, move |this, input, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    let typed = input.read(cx).value().to_string();
                    this.figure_typed(what, &typed, cx);
                }
            })
            .detach();
            self.simulation.fields.insert(what, (made, false));
        }
        let (state, bad) = &self.simulation.fields[&what];
        let err = self.theme.err;
        field(state, &self.theme, window, cx)
            .h(px(21.))
            .px(px(6.))
            .rounded(px(5.))
            .when(*bad, |s| s.border_color(err))
    }

    pub(super) fn figure_typed(&mut self, what: Figure, typed: &str, cx: &mut Context<Self>) {
        let typed = typed.trim();
        let blank = typed.is_empty();
        let rail = |this: &Self, net| this.simulation.rails.iter().find(|r| r.net == net).cloned();
        let good = match what {
            Figure::Volts(net) => {
                let v = figure(typed).filter(|v| (0.001..=10_000.).contains(&v.abs()));
                if let (Some(v), Some(mut r)) = (v, rail(self, net)) {
                    r.volts = Some(v);
                    self.simulation
                        .rails
                        .iter_mut()
                        .filter(|o| o.net == net)
                        .for_each(|o| *o = r.clone());
                    let used = self.supply_of(net).is_some() || self.has_load(&r);
                    if let (Some(part), true) = (r.source, used) {
                        self.change_setup(cx, |s| s.feed(net, part, v));
                    }
                }
                v.is_some()
            }
            Figure::Takes(net, part) => {
                let v = demand(typed);
                if let (true, Some(r)) = (v.is_some() || blank, rail(self, net)) {
                    self.change_setup(cx, |s| s.draw(&r, part, v));
                }
                v.is_some() || blank
            }
            Figure::Watts(part) => {
                let v = figure(typed.trim_end_matches(['W', 'w'])).filter(|v| (0. ..=10_000.).contains(v));
                if v.is_some() || blank {
                    self.change_setup(cx, |s| s.warm(part, v));
                }
                v.is_some() || blank
            }
            Figure::Air => {
                let v = figure(typed).filter(|v| (-60. ..=150.).contains(v));
                if let Some(v) = v {
                    self.change_setup(cx, |s| s.setup.air.ambient_c = v);
                }
                v.is_some()
            }
            Figure::Hole => {
                let v = figure(typed.trim_end_matches("mm")).filter(|v| (0.05..=10.).contains(v));
                if v.is_some() || blank {
                    self.change_setup(cx, |s| s.setup.copper.unset_hole_mm = v);
                }
                v.is_some() || blank
            }
            Figure::Target(_)
            | Figure::Tolerance(_)
            | Figure::Outside
            | Figure::Hertz
            | Figure::WidthOhms(_)
            | Figure::WidthGap(_) => self.signal_figure_typed(what, typed, cx),
        };
        if let Some(f) = self.simulation.fields.get_mut(&what) {
            f.1 = !good;
        }
        cx.notify();
    }
}

/// Three figures that count, without needless noughts.
pub(super) fn figure_of(v: f64) -> String {
    let places = match v.abs() {
        a if a >= 100. => 0,
        a if a >= 10. => 1,
        a if a >= 1. || a == 0. => 2,
        _ => 3,
    };
    format!("{v:.places$}")
}
