//! What the panel shows before the first question: what the assistant needs, what is sent, and something to begin with.
//! While the assistant is off, it says what it does, and has the button that switches it on.
//!
//! - `questions`: first questions that suit the open design

mod questions;

use ecad_assist::Kind;
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};

use crate::{
    theme::Theme,
    widgets::{main_button, press, switch, wash},
    workspace::Workspace,
};

/// What it can do, stage by stage.
const STAGES: [(&str, &str); 4] = [
    ("Schematic", "Parts and wiring"),
    ("Board", "Outline and placement"),
    ("Routing", "Tracks, vias and areas"),
    ("Checks", "Rules and simulations"),
];
const ACCEPT: &str =
    "Say what you want built, changed or explained. Changes are shown to you first, to accept or reject.";
pub(super) const DELETES: &str = "That also deletes its conversations.";
pub(super) const PRIVATE: &str =
    "Nothing of this project is sent. This is saved in the project, so it holds for everyone who opens it.";

impl Workspace {
    pub(super) fn assistant_start(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let page = div().flex().flex_col().gap(px(14.));
        if !self.settings.assistant {
            return page
                .child(stages(theme))
                .child(self.needs_part(cx))
                .child(sent(sent_to(self.agent_kind()), theme));
        }
        if self.file.is_none() {
            return page
                .child(self.needs_part(cx))
                .child(grey("No project open. Open one to ask about it.", theme));
        }
        let is_private = self.assistant.is_private;
        let needs = (!is_private).then(|| self.needs_part(cx));
        let sent = self.privacy_part(cx);
        let earlier = self.conversations_part(cx);
        if !self.can_ask() {
            return page.children(needs).child(sent).children(earlier);
        }
        let questions = self.questions_part(cx);
        match earlier {
            // Whoever has been here before knows the rest.
            Some(earlier) => page.child(earlier).child(questions).children(needs).child(sent),
            None => page.child(sent).child(questions).child(stages(theme)).children(needs),
        }
    }

    /// Below the page while the assistant is off. Nothing is asked, sent or kept before this is pressed.
    pub(super) fn switch_on_part(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = main_button("useassistant", "Use the assistant", &self.theme).w_full();
        div()
            .flex_none()
            .px(px(14.))
            .py(px(10.))
            .child(on.on_click(cx.listener(|this, _, window, cx| {
                this.switch_assistant(cx);
                this.focus_assistant(window, cx);
            })))
            .into_any_element()
    }

    /// What has to be there. Once it all is, one line says so.
    fn needs_part(&self, cx: &mut Context<Self>) -> Div {
        let part = div().child(title("What it needs"));
        match self.assistant.account.program().is_some() && self.settings.assistant {
            true => part.child(self.account_line(cx)),
            false => part.child(self.account_steps(cx)),
        }
    }

    fn privacy_part(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let is_private = self.assistant.is_private;
        let name = "Keep this project private";
        let switch = switch("private", name, is_private, theme)
            .on_click(cx.listener(move |this, _, _, cx| this.keep_private(!is_private, cx)));
        let words = match is_private {
            true => PRIVATE.to_owned(),
            false => sent_to(self.agent_kind()),
        };
        sent(words, theme)
            .child(line().child(div().flex_1().child(name)).child(switch))
            .when(self.has_conversations(), |s| s.child(grey(DELETES, theme)))
            .children((!is_private).then(|| self.web_part(cx)))
    }

    fn web_part(&self, cx: &mut Context<Self>) -> Div {
        let (theme, is_on) = (&self.theme, self.assistant.documents.is_web_allowed());
        let name = "Fetch datasheets from the web";
        let switch =
            switch("web", name, is_on, theme).on_click(cx.listener(move |this, _, _, cx| this.set_web(!is_on, cx)));
        div()
            .child(line().child(div().flex_1().child(name)).child(switch))
            .child(grey(web(self.agent_kind()), theme))
    }

    fn questions_part(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let lines = self.first_questions().into_iter().enumerate().map(|(at, words)| {
            let asked = words.clone();
            press(("suggested", at), words.clone(), theme)
                .mx(px(-6.))
                .px(px(6.))
                .py(px(4.))
                .whitespace_normal()
                .text_color(theme.link)
                .child(wash(theme.raised, 6.))
                .child(div().relative().min_w_0().child(words))
                .on_click(cx.listener(move |this, _, window, cx| this.begin_with(&asked, window, cx)))
        });
        div().child(title("To begin with")).children(lines)
    }

    /// Asks it, or puts its beginning into the box for the user to complete.
    fn begin_with(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(beginning) = words.strip_suffix('…') else {
            return self.ask_words(words.to_owned(), cx);
        };
        self.inputs.ask.update(cx, |input, cx| {
            input.set_value("", window, cx);
            // Unlike the other, this leaves the cursor at the end.
            input.insert(format!("{beginning} "), window, cx);
            input.focus(window, cx);
        });
    }
}

/// What is sent, and who gets it.
pub(super) fn sent_to(kind: Kind) -> String {
    format!(
        "What the assistant reads of this design and of datasheets goes to {}, under your own account. Nothing is sent \
         before your first message. Conversations are kept on this computer, outside the project.",
        kind.company()
    )
}

fn stages(theme: &Theme) -> Div {
    let lines = STAGES.map(|(stage, words)| {
        let stage = div().flex_none().w(px(76.)).child(stage);
        let words = grey(words, theme).flex_1().min_w_0();
        div().flex().py(px(3.)).child(stage).child(words)
    });
    div()
        .child(title("What it can do"))
        .children(lines)
        .child(grey(ACCEPT, theme).pt(px(4.)))
}

fn sent(words: impl Into<SharedString>, theme: &Theme) -> Div {
    div().child(title("What is sent")).child(grey(words, theme))
}

pub(super) fn grey(words: impl Into<SharedString>, theme: &Theme) -> Div {
    div().text_color(theme.ink3).child(words.into())
}

pub(super) fn title(words: &'static str) -> Div {
    div().h(px(24.)).font_weight(FontWeight::SEMIBOLD).child(words)
}

pub(super) fn line() -> Div {
    div().flex().items_center().gap(px(8.)).min_h(px(30.))
}

/// Where datasheets come from, and what goes out for that.
pub(super) fn web(kind: Kind) -> &'static str {
    match kind.can_search() {
        true => {
            "Datasheets come from their makers. A web search finds those that have moved. Part names, search words and the \
             addresses of PDFs go out."
        }
        false => "Datasheets come from their makers. Only the addresses of PDFs go out.",
    }
}
