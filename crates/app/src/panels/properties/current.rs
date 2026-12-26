//! The current a track or via can carry against what it has to, with a bar and one sentence about it.

use gpui::{AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{simulate::Needs, theme::Theme, widgets::share_bar, workspace::Workspace};

/// From which share of what it can carry on a track is said to be close to its limit.
const CLOSE: f64 = 0.8;

/// What there is to say about a current.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    /// Nothing is known of what it has to carry.
    Unknown,
    Enough,
    Close,
    TooLittle,
    /// The whole net takes more, but how much of that comes this way is not known.
    LessThanNet,
}

impl Workspace {
    /// The section for copper that carries so many `amps`. `source` says by which formula, for a rise of 10 °C.
    pub(super) fn current_section(
        &mut self,
        amps: f64,
        needs: Option<Needs>,
        source: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let verdict = Verdict::of(amps, needs);
        let can = div()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(in_amps(amps));
        let needed = needs.map(|needs| match needs {
            Needs::Here(needed) => format!("needs {}", in_amps(needed)),
            Needs::Net(needed) => format!("the net takes {}", in_amps(needed)),
        });
        let figures = div()
            .flex()
            .items_baseline()
            .justify_between()
            .child(can)
            .children(needed.map(|needed| div().text_color(theme.ink3).child(needed)));
        let bar = verdict.colour(theme).zip(needs).map(|(colour, needs)| {
            let (Needs::Here(needed) | Needs::Net(needed)) = needs;
            div().mt(px(7.)).child(share_bar((needed / amps) as f32, colour, theme))
        });
        let sentence = div()
            .mt(px(6.))
            .text_size(px(12.))
            .text_color(theme.ink3)
            .child(format!("{} a 10 °C rise, by {source}.", verdict.in_words()));
        let body = div()
            .debug_selector(|| "current".into())
            .child(figures)
            .children(bar)
            .child(sentence);
        self.section("Current", "", vec![body.into_any_element()], window, cx)
    }
}

impl Verdict {
    fn of(amps: f64, needs: Option<Needs>) -> Self {
        match needs {
            None => Self::Unknown,
            Some(Needs::Net(needed)) if needed > amps => Self::LessThanNet,
            Some(Needs::Here(needed)) if needed > amps => Self::TooLittle,
            Some(Needs::Here(needed) | Needs::Net(needed)) if needed > CLOSE * amps => Self::Close,
            Some(_) => Self::Enough,
        }
    }

    fn colour(self, theme: &Theme) -> Option<Hsla> {
        match self {
            Self::Unknown | Self::LessThanNet => None,
            Self::Enough => Some(theme.ok),
            Self::Close => Some(theme.gold_text),
            Self::TooLittle => Some(theme.err),
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Self::Unknown => "The most for",
            Self::Enough => "Enough. For",
            Self::Close => "Close to its limit. For",
            Self::TooLittle => "Too little. For",
            Self::LessThanNet => "Not enough for all of it. Simulate the current to see how much flows here. For",
        }
    }
}

fn in_amps(amps: f64) -> String {
    // The space keeps the figure and its unit on one line.
    format!("{amps:.2}\u{a0}A")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_flows_here_can_be_too_much() {
        let of = |needs| Verdict::of(1., Some(needs));
        assert_eq!(Verdict::of(1., None), Verdict::Unknown);
        assert_eq!(of(Needs::Here(0.8)), Verdict::Enough);
        assert_eq!(of(Needs::Here(0.81)), Verdict::Close);
        assert_eq!(of(Needs::Here(1.)), Verdict::Close);
        assert_eq!(of(Needs::Here(1.01)), Verdict::TooLittle);
        assert_eq!(of(Needs::Net(0.5)), Verdict::Enough);
        assert_eq!(of(Needs::Net(1.01)), Verdict::LessThanNet);
    }
}
