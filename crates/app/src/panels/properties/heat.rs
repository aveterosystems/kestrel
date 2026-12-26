//! How warm the board gets under a part against what a board may reach, once the heat has been worked out.

use gpui::{AnyElement, Context, Window, prelude::*};

use crate::{
    simulate::{PartWarmth, give_or_take},
    widgets::measured,
    workspace::Workspace,
};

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
        let colour = match warmth.keeps_cool {
            Some(true) => theme.ok,
            Some(false) => theme.err,
            None => theme.gold_text,
        };
        let limit = Some(format!("limit {}", in_degrees(warmth.limit)));
        let bar = Some((warmth.share() as f32, colour));
        let hottest = format!(
            "{}\u{a0}°C",
            give_or_take(warmth.hottest, warmth.within).replace(' ', "\u{a0}")
        );
        let body = measured(hottest, limit, bar, warmth.in_words(), theme);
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
        let verdict = match self.keeps_cool {
            Some(true) => "",
            Some(false) => "Too hot. ",
            None => "It may get too hot, as the limit is within its likely range. ",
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

    fn at(hottest: f64, keeps_cool: Option<bool>) -> PartWarmth {
        PartWarmth {
            hottest,
            within: 10.,
            limit: 85.,
            keeps_cool,
            inside: None,
            watts: 0.42,
            air: 25.,
        }
    }

    #[test]
    fn the_bar_shows_the_rise_above_the_air() {
        assert!((at(55., Some(true)).share() - 0.5).abs() < 1e-9);
        let in_hot_air = PartWarmth {
            air: 90.,
            ..at(95., Some(false))
        };
        assert!(in_hot_air.share() > 1.);
    }

    #[test]
    fn it_says_no_more_than_is_known() {
        let words = |warmth: PartWarmth| warmth.in_words().replace('\u{a0}', " ");
        let cool = at(50., Some(true));
        assert_eq!(
            words(cool),
            "The hottest spot of the board beneath it. It gives off 0.42 W, in air at 25 °C."
        );
        assert!(words(at(99., Some(false))).starts_with("Too hot."));
        assert!(words(at(80., None)).starts_with("It may get too hot"));
        let known = PartWarmth {
            inside: Some(61.4),
            ..cool
        };
        assert!(words(known).contains("Inside the part it is 61 °C."));
    }
}
