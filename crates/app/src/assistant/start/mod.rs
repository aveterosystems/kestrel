//! What the panel shows before the first question: what is still missing, earlier conversations, something to begin with,
//! and in one line who gets what is asked.
//! While the assistant is off, it says what it does, and has the button that switches it on.
//!
//! - `questions`: first questions that suit the open design

mod questions;

use ecad_assist::Kind;
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};

use crate::{
    settings_window::SettingsPage,
    theme::Theme,
    widgets::{icon, icons, link, main_button, press, switch, wash},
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
            let kind = self.agent_kind();
            let sent = format!(
                "Your questions and what it reads of the design go to {}, under your own account.{} Nothing is sent \
                 before your first message.",
                kind.company(),
                use_of_it(kind)
            );
            return page
                .child(stages(theme))
                .child(self.needs_part(cx))
                .child(div().child(title("What is sent")).child(grey(sent, theme)));
        }
        if self.file.is_none() {
            return page
                .children(self.missing_part(cx))
                .child(grey("No project open. Open one to ask about it.", theme));
        }
        if self.assistant.is_private {
            return page.child(self.private_part(cx));
        }
        let questions = self.can_ask().then(|| self.questions_part(cx));
        page.children(self.missing_part(cx))
            .children(self.conversations_part(cx))
            .children(questions)
    }

    /// Over the box until something has been asked: who gets it, and the way to what can be kept back.
    pub(super) fn sent_line(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let privacy = link("privacy", "Privacy", theme).on_click(cx.listener(|this, _, window, cx| {
            this.open_settings(Some(SettingsPage::Assistant), window, cx);
        }));
        let kind = self.agent_kind();
        // Whoever asks should know it before, and not only in Settings.
        let use_of_it = if use_of_it(kind).is_empty() {
            ""
        } else {
            ", which may use it"
        };
        let words = format!("Design data goes to {}{use_of_it}", kind.company());
        line()
            .flex_none()
            .px(px(14.))
            .pb(px(6.))
            .text_size(px(12.))
            .child(grey(words, theme).flex_1().min_w_0())
            .child(privacy)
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
        match self.assistant.account.is_signed_in() {
            true => part.child(self.account_line(cx)),
            false => part.child(self.account_steps(cx)),
        }
    }

    /// The same as long as something is missing or unsure.
    fn missing_part(&self, cx: &mut Context<Self>) -> Option<Div> {
        let account = &self.assistant.account;
        // It is found at once as a rule, and what comes and goes again only disturbs.
        let is_fine = account.is_signed_in() || account.is_being_looked_for();
        (!is_fine).then(|| self.needs_part(cx))
    }

    /// Of a project that is private, and the way out of that.
    fn private_part(&self, cx: &mut Context<Self>) -> Div {
        let name = "Keep this project private";
        let switch = switch("private", name, true, &self.theme)
            .on_click(cx.listener(|this, _, _, cx| this.keep_private(false, cx)));
        div()
            .child(line().child(div().flex_1().child(name)).child(switch))
            .child(grey(PRIVATE, &self.theme))
    }

    fn questions_part(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let lines = self.first_questions().into_iter().enumerate().map(|(at, words)| {
            let asked = words.clone();
            press(("suggested", at), words.clone(), theme)
                .gap(px(8.))
                .px(px(10.))
                .py(px(7.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme.line)
                .whitespace_normal()
                .child(wash(theme.raised, 8.))
                .child(div().relative().flex_1().min_w_0().child(words))
                .child(
                    div()
                        .relative()
                        .text_color(theme.ink3)
                        .child(icon(icons::NEXT).size(px(14.))),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.begin_with(&asked, window, cx)))
        });
        let lines = div().flex().flex_col().gap(px(6.)).children(lines);
        div().child(title("To begin with")).child(lines)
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
        "What the assistant reads of this design and of datasheets goes to {}, under your own account.{} \
         Nothing is sent before your first message. Conversations are kept on this computer, outside the project.",
        kind.company(),
        use_of_it(kind)
    )
}

/// What its maker does with what is sent, where the terms for everyone's own account say more than that it answers.
pub(super) fn use_of_it(kind: Kind) -> &'static str {
    match kind {
        Kind::Gemini => " Google may use what is sent to improve its products, and its staff may read it.",
        Kind::Claude | Kind::Codex => "",
    }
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
