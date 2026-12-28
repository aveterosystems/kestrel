//! Who answers: an agent, with which of its models and how much effort, and how that is said and shown.

use ecad_assist::Kind;
use gpui::{Div, ElementId, IntoElement, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};

use crate::{
    theme::Theme,
    widgets::{icon, icons, tip},
    workspace::Workspace,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::assistant) struct Answerer {
    pub kind: Kind,
    /// "Opus 5.5". `None` until the agent has said it, where it was left to the agent.
    pub model: Option<String>,
    /// "high". `None` where it was left to the agent.
    pub effort: Option<String>,
}

impl Answerer {
    /// "Opus 5.5".
    pub fn name(&self) -> &str {
        self.model.as_deref().unwrap_or(self.kind.model())
    }

    /// "Opus 5.5, high effort".
    pub fn with_effort(&self) -> String {
        match &self.effort {
            None => self.name().to_owned(),
            Some(effort) => format!("{}, {} effort", self.name(), effort_name(effort).to_lowercase()),
        }
    }

    /// "Claude Code: Opus 5.5, high effort".
    pub fn in_full(&self) -> String {
        match (&self.model, &self.effort) {
            (None, None) => self.kind.name().to_owned(),
            _ => format!("{}: {}", self.kind.name(), self.with_effort()),
        }
    }
}

pub(in crate::assistant) fn effort_name(effort: &str) -> String {
    if effort == "xhigh" {
        return "Extra high".to_owned();
    }
    let mut letters = effort.chars();
    letters
        .next()
        .map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// The logo of who makes the model. It is theirs, and only says who answers.
pub(in crate::assistant) fn logo(kind: Kind, theme: &Theme) -> impl IntoElement + use<> {
    let (picture, colour) = match kind {
        Kind::Claude => (icons::CLAUDE, rgb(0x00d9_7757).into()),
        Kind::Codex => (icons::OPENAI, theme.ink),
        Kind::Gemini => (icons::GEMINI, rgb(0x0042_85f4).into()),
    };
    div().flex_none().text_color(colour).child(icon(picture).size(px(14.)))
}

/// The logo and the name of the model. The rest shows when the pointer rests on it.
pub(super) fn signature(id: impl Into<ElementId>, by: &Answerer, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .min_w_0()
        .text_color(theme.ink2)
        .child(logo(by.kind, theme))
        .child(div().min_w_0().truncate().child(by.name().to_owned()))
        .tooltip(tip(theme, by.in_full(), String::new()))
}

impl Workspace {
    /// Where another agent takes the conversation over.
    pub(super) fn handover(&self, id: u64, from: &Answerer, to: &Answerer) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let line = || div().flex_1().min_w(px(8.)).h(px(1.)).bg(theme.line);
        let words = SharedString::from(format!("Handed over from {} to {}", from.name(), to.name()));
        div()
            .id(("handover", id))
            .aria_label(words)
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.))
            .child(line())
            .child(signature(("from", id), from, theme))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.ink3)
                    .child(icon(icons::NEXT).size(px(14.))),
            )
            .child(signature(("to", id), to, theme))
            .child(line())
    }
}
