//! The boxes figures are typed in. A figure counts once it is entered or its box is left, so that half of a number never
//! does.

use gpui::{Context, Div, Entity, SharedString, Styled, Window, prelude::*, px};
use gpui_base::input::{InputEvent, InputState};

use crate::{
    editing::typed::put_in,
    simulate::{
        Figure,
        figures::{demand, figure},
    },
    widgets::field,
    workspace::Workspace,
};

/// A box, and what became of the words in it.
pub(super) struct Field {
    pub input: Entity<InputState>,
    /// The words that count now.
    taken: String,
    /// What was entered cannot be used.
    pub wrong: bool,
    /// The figure may be another one by now, so the box is filled in again when it is next shown.
    pub is_old: bool,
}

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
            let guess = self.emission_guess(what);
            let empty = match what {
                _ if guess.is_some() => guess.as_deref().unwrap_or_default(),
                Figure::NewProtocol => "Name",
                Figure::NewProtocolEdge => "ps",
                Figure::CablePins(_) => "All",
                Figure::SeriesOhms(_) => "None",
                Figure::EndOhms(..) | Figure::EndFarads(..) => "Open",
                Figure::BoardLimit => "85",
                Figure::Ripple(_) => "2",
                Figure::RegulatorOhms(_) => "1",
                Figure::RegulatorHenries(_) => "20",
                Figure::CableLength => "1",
                _ => "–",
            };
            let made = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(empty);
                s.set_accessibility(
                    gpui_base::input::InputAccessibility::new(Some(gpui::Role::TextInput)).with_label(Some(name)),
                );
                s.set_value(value.clone(), window, cx);
                s
            });
            cx.subscribe_in(&made, window, move |this, input, e: &InputEvent, window, cx| {
                let words = input.read(cx).value().trim().to_owned();
                match e {
                    InputEvent::PressEnter { .. } if matches!(what, Figure::NewProtocol | Figure::NewProtocolEdge) => {
                        this.add_typed_protocol(cx)
                    }
                    InputEvent::PressEnter { .. } => {
                        let before = this.versions();
                        this.setup_figure_entered(what, &words, false, cx);
                        this.entered_in(input, before, cx);
                        // What is typed next goes in its place.
                        input.update(cx, |input, cx| input.select_all(window, cx));
                    }
                    InputEvent::Change => this.typed_in(input, cx),
                    InputEvent::Blur => this.setup_figure_entered(what, &words, true, cx),
                    _ => {}
                }
            })
            .detach();
            let made = Field {
                input: made,
                taken: value,
                wrong: false,
                is_old: false,
            };
            self.simulation.fields.insert(what, made);
        } else if self.simulation.fields[&what].is_old {
            let value = value(self);
            self.refill_figure(what, value, window, cx);
        }
        let Field { input, wrong, .. } = &self.simulation.fields[&what];
        let err = self.theme.err;
        field(input, &self.theme, window, cx)
            .h(px(21.))
            .px(px(6.))
            .rounded(px(5.))
            .when(*wrong, |s| s.border_color(err))
    }

    /// Keeps the keyboard in the box, so that one step back can follow another.
    fn refill_figure(&mut self, what: Figure, value: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.simulation.fields.get_mut(&what) else {
            return;
        };
        put_in(&field.input, &value, window, cx);
        (field.taken, field.wrong, field.is_old) = (value, false, false);
    }

    fn setup_figure_entered(&mut self, what: Figure, words: &str, leaving: bool, cx: &mut Context<Self>) {
        // A box that is gone was about something that is no longer on show.
        let Some(field) = self.simulation.fields.get_mut(&what).filter(|field| !field.is_old) else {
            return;
        };
        if field.taken == words {
            field.wrong = false;
            return cx.notify();
        }
        self.figure_typed(what, words, cx);
        match self.simulation.fields.get_mut(&what) {
            Some(field) if !field.wrong => field.taken = words.to_owned(),
            Some(_) if leaving => {
                // It is made again with the figure that still counts.
                self.simulation.fields.remove(&what);
                self.flash(format!("“{words}” isn't valid here. The value wasn't changed."), cx);
            }
            _ => {}
        }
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
            Figure::Body(part, which) => {
                let v = figure(typed).filter(|v| (0.001..=10_000.).contains(v));
                if v.is_some() || blank {
                    self.change_body(part, which, v, cx);
                }
                v.is_some() || blank
            }
            Figure::Sink(part, which) => self.sink_figure_typed(part, which, typed, cx),
            Figure::Air => {
                let v = figure(typed).filter(|v| (-60. ..=150.).contains(v));
                if let Some(v) = v {
                    self.change_setup(cx, |s| s.setup.air.ambient_c = v);
                }
                v.is_some()
            }
            Figure::BoardLimit => {
                let v = figure(typed).filter(|v| (0. ..=300.).contains(v));
                if v.is_some() || blank {
                    self.change_setup(cx, |s| s.setup.board_limit_c = v);
                }
                v.is_some() || blank
            }
            Figure::Wind => {
                // Faster than this no fan blows over a board.
                let v = if blank {
                    Some(0.)
                } else {
                    figure(typed.trim_end_matches("m/s")).filter(|v| (0. ..=30.).contains(v))
                };
                if let Some(v) = v {
                    self.change_setup(cx, |s| s.setup.air.speed = v);
                }
                v.is_some()
            }
            Figure::CableSize(..) | Figure::CablePins(_) | Figure::CableAmps(_) => {
                self.cable_figure_typed(what, typed, cx)
            }
            Figure::Reading(row) => self.reading_typed(row, typed, cx),
            Figure::Hole => {
                let v = figure(typed.trim_end_matches("mm")).filter(|v| (0.05..=10.).contains(v));
                if v.is_some() || blank {
                    self.change_setup(cx, |s| s.setup.copper.unset_hole_mm = v);
                }
                v.is_some() || blank
            }
            Figure::Target(_)
            | Figure::Tolerance(_)
            | Figure::Edge(_)
            | Figure::ProtocolEdge(_)
            | Figure::Hertz
            | Figure::WidthOhms(_)
            | Figure::WidthGap(_) => self.signal_figure_typed(what, typed, cx),
            Figure::DriverOhms(_) | Figure::SeriesOhms(_) | Figure::EndOhms(..) | Figure::EndFarads(..) => {
                self.wiring_figure_typed(what, typed, cx)
            }
            Figure::SupplyVolts(_)
            | Figure::Ripple(_)
            | Figure::Step(_)
            | Figure::UpTo(_)
            | Figure::RegulatorOhms(_)
            | Figure::RegulatorHenries(_) => self.ripple_figure_typed(what, typed, cx),
            Figure::EmitHertz
            | Figure::EmitRise
            | Figure::EmitDuty
            | Figure::EmitAmps
            | Figure::CableLength
            | Figure::FieldHeight => self.emission_figure_typed(what, typed, cx),
            // They count together, once both are there.
            Figure::NewProtocol | Figure::NewProtocolEdge => true,
        };
        if let Some(f) = self.simulation.fields.get_mut(&what) {
            f.wrong = !good;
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
