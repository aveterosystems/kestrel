//! Why there is no answer, and the button that helps.

use std::time::SystemTime;

use ecad_assist::{Failure, Kind};
use gpui::{Context, Div, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::Item;
use crate::{assistant::dates::when, widgets::button, workspace::Workspace};

impl Workspace {
    /// The button is only there while nothing has been asked since.
    pub(super) fn failure(&self, item: &Item, kind: Kind, why: &Failure, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let is_last = self.assistant.talk.items.last().is_some_and(|last| last.id == item.id);
        let is_account = matches!(why, Failure::Missing | Failure::TooOld | Failure::SignedOut);
        let is_other = kind != self.agent_kind();
        if is_last && is_account && !is_other && self.assistant.account.program().is_none() {
            return self.account_line(cx);
        }
        let now = SystemTime::now();
        let colour = match why {
            Failure::Limit { .. } => theme.warn,
            _ => theme.err,
        };
        let again = (is_last && (is_other || helps_again(why, now))).then(|| {
            let again = button("tryagain", "Try again", theme);
            again.on_click(cx.listener(|this, _, _, cx| this.ask_the_last_again(cx)))
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .child(div().text_color(colour).child(in_words(kind, why, now)))
            .children(again)
    }
}

/// Before the limit has ended, asking again would only fail again.
fn helps_again(why: &Failure, now: SystemTime) -> bool {
    !matches!(why, Failure::Limit { ends: Some(ends) } if *ends > now)
}

/// What is wrong, and what to do about it.
pub(in crate::assistant) fn in_words(kind: Kind, why: &Failure, now: SystemTime) -> SharedString {
    let (name, model, account) = (kind.name(), kind.model(), kind.account());
    let said = |begin: String, said: &str, end: &str| match said {
        "" => format!("{begin}. {end}"),
        said => format!("{begin}. It said: {said}"),
    };
    match why {
        Failure::Missing => format!("{name} isn't installed.").into(),
        Failure::TooOld => format!("{name} is too old for the assistant. Update it and try again.").into(),
        Failure::SignedOut => format!("You weren't signed in to {name}.").into(),
        Failure::Forgotten => format!("{name} doesn't have this conversation any more. Try again to go on.").into(),
        Failure::NoModel => "This model isn't available to your account. Choose another below and try again.".into(),
        Failure::Limit { ends: None } => format!("You've reached the limit of your {account}. Try again later.").into(),
        Failure::Limit { ends: Some(ends) } => {
            let verb = if *ends > now { "ends" } else { "ended" };
            format!("You've reached the limit of your {account}. It {verb} {}.", when(*ends)).into()
        }
        Failure::Offline => format!("Couldn't reach {model}. Check your internet connection and try again.").into(),
        Failure::Busy => format!("{model} is busy at the moment. Try again in a few minutes.").into(),
        Failure::OwnTool(tool) => {
            format!("{name} was closed, because it began to use a tool of its own ({tool}). Try again.").into()
        }
        Failure::Ended(words) => said(format!("{name} stopped before it answered"), words, "Try again.").into(),
        Failure::Other(words) => said(format!("{model} couldn't answer"), words, "Try again.").into(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn asking_again_is_offered_once_the_limit_has_ended() {
        let ends = SystemTime::now();
        let limit = Failure::Limit { ends: Some(ends) };
        let (before, after) = (ends - Duration::from_secs(60), ends + Duration::from_secs(60));
        assert!(!helps_again(&limit, before) && in_words(Kind::Claude, &limit, before).contains("It ends "));
        assert!(
            helps_again(&limit, after)
                && in_words(Kind::Codex, &limit, after).contains("your ChatGPT account. It ended ")
        );
        assert!(helps_again(&Failure::Offline, before));
    }

    #[test]
    fn what_the_program_said_is_passed_on() {
        let now = SystemTime::now();
        let words = |why: Failure| in_words(Kind::Claude, &why, now);
        assert_eq!(
            words(Failure::Ended("Killed".to_owned())),
            "Claude Code stopped before it answered. It said: Killed"
        );
        assert_eq!(
            words(Failure::Other(String::new())),
            "Claude couldn't answer. Try again."
        );
    }
}
