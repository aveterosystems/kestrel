//! How warm the board gets under a part against what a board may reach, once the heat has been worked out.

use gpui::{AnyElement, Context, Window, prelude::*};

use super::current::CLOSE;
use crate::{simulate::PartWarmth, widgets::measured, workspace::Workspace};

impl Workspace {
    /// `None` while there is no answer for this part and the board as it is.
    pub(super) fn heat_section(
        &mut self,
        reference: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let warmth = self.simulation.part_warmth(&self.design, reference)?;
        let theme = &self.theme;
        let share = warmth.share();
        let colour = match share {
            share if share > 1. => theme.err,
            share if share > CLOSE => theme.gold_text,
            _ => theme.ok,
        };
        let limit = Some(format!("limit {}", in_degrees(warmth.limit)));
        let bar = Some((share as f32, colour));
        let body = measured(in_degrees(warmth.hottest), limit, bar, warmth.in_words(), theme);
        let body = body.debug_selector(|| "heat".into()).into_any_element();
        Some(self.section("Heat", "", vec![body], window, cx))
    }
}

impl PartWarmth {
    /// How much of the rise above the air that the limit allows is used.
    fn share(&self) -> f64 {
        let allowed = self.limit - self.air;
        if allowed > 0. {
            (self.hottest - self.air) / allowed
        } else {
            f64::INFINITY
        }
    }

    fn in_words(&self) -> String {
        let verdict = match self.share() {
            share if share > 1. => "Too hot. ",
            share if share > CLOSE => "Near its limit. ",
            _ => "",
        };
        let inside = self.inside.map_or(String::new(), |inside| {
            format!(" Inside the part it is {}.", in_degrees(inside))
        });
        let (watts, air) = (self.watts, in_degrees(self.air));
        format!(
            "{verdict}The hottest spot of the board beneath it.{inside} It gives off {watts:.2}\u{a0}W, in air at {air}."
        )
    }
}

fn in_degrees(celsius: f64) -> String {
    // The space keeps the figure and its unit on one line.
    format!("{celsius:.0}\u{a0}°C")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hottest: f64) -> PartWarmth {
        PartWarmth {
            hottest,
            limit: 85.,
            inside: None,
            watts: 0.42,
            air: 25.,
        }
    }

    #[test]
    fn what_counts_is_the_rise_above_the_air() {
        assert!((at(55.).share() - 0.5).abs() < 1e-9);
        assert!(at(73.).in_words().starts_with("The hottest spot"));
        assert!(at(74.).in_words().starts_with("Near its limit."));
        assert!(at(86.).in_words().starts_with("Too hot."));
        let in_hot_air = PartWarmth { air: 90., ..at(95.) };
        assert!(in_hot_air.in_words().starts_with("Too hot."));
    }

    #[test]
    fn the_inside_is_named_only_where_it_is_known() {
        let words = |warmth: PartWarmth| warmth.in_words().replace('\u{a0}', " ");
        assert_eq!(
            words(at(50.)),
            "The hottest spot of the board beneath it. It gives off 0.42 W, in air at 25 °C."
        );
        let known = PartWarmth {
            inside: Some(61.4),
            ..at(50.)
        };
        assert!(words(known).contains("Inside the part it is 61 °C."));
    }
}
