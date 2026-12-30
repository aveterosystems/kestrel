//! The assistant in the Settings window: switching it on, setting up the agent it runs on, and what is kept.

use gpui::{Context, ParentElement, Styled, div, prelude::*, px};

use ecad_assist::Kind;

use super::start::{DELETES, PRIVATE, sent_to, use_of_it, web};
use crate::{
    settings::home::from_home,
    settings_window::{Group, Of, Row},
    widgets::{button, switch},
    workspace::Workspace,
};

const OFF: &str = "When off, it has no panel, and nothing runs or is sent.";
const LOGS: &str = "What it was told, each tool it used, the answers and the times. Kept on this computer. Private projects \
                    are left out. Holds from the next question on.";
const STOPS: &str = "You look at the circuit, the placement and the routing before it goes on.";

const AGENTS: [(Kind, &str); Kind::ALL.len()] = [
    (Kind::Claude, "Claude Code"),
    (Kind::Codex, "Codex"),
    (Kind::Gemini, "Antigravity"),
];

impl Workspace {
    /// What holds for every project.
    pub(crate) fn assistant_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let is_on = self.settings.assistant;
        let on = switch("assistant", "Use the assistant", is_on, &self.theme)
            .debug_selector(|| "Use the assistant".into())
            .on_click(cx.listener(|this, _, _, cx| {
                this.switch_assistant(cx);
                this.look_for_account_once(cx);
            }));
        let on = Row::new("Use the assistant", on).about(OFF).found_by("AI agent");
        let steps = Row::whole("Sign in Install Update Version Account", self.account_steps(cx));
        let mut groups = vec![
            Group::new("Assistant", vec![on]),
            Group::new("Agent", vec![self.agent_row(cx), steps]),
        ];
        if !is_on {
            return groups;
        }
        groups.extend(self.assistant_project_settings(cx));
        let stops = self.settings.assistant_stops;
        let stop = switch("stops", "Stop after each stage", stops, &self.theme)
            .debug_selector(|| "Stop after each stage".into())
            .on_click(cx.listener(move |this, _, _, cx| this.set_stops(!stops, cx)));
        let mut answers = vec![];
        if self.assistant.account.program().is_some() {
            let model = Row::new("Model and effort", self.model_chooser(cx));
            answers.push(model.about("Holds from the next question on."));
        }
        answers.push(Row::new("Stop after each stage", stop).about(STOPS).found_by("plan"));
        groups.push(Group::new("Answers", answers));
        groups.push(self.kept_settings(cx));
        groups
    }

    /// Which program answers. Each is the user's own, with an account of its own.
    fn agent_row(&self, cx: &mut Context<Self>) -> Row {
        let of = Of {
            now: self.agent_kind(),
            usual: Kind::default(),
            set: Self::choose_agent,
        };
        let row = self.seg_row(("agent", "Runs on"), &AGENTS, of, cx);
        let about = "A program on this computer, on your own account with its maker. Antigravity runs Gemini.";
        row.about(format!("{about}{}", use_of_it(self.agent_kind())))
            .found_by("Claude Gemini Google OpenAI ChatGPT Anthropic")
    }

    /// Where conversations and datasheets are.
    fn kept_settings(&self, cx: &mut Context<Self>) -> Group {
        let folder = |name: &'static str, path: Option<std::path::PathBuf>, cx: &mut Context<Self>| {
            // There is nothing to show before the first is kept.
            let path = path.filter(|path| path.is_dir())?;
            let shown = from_home(&path);
            let show = button(name, "Show in folder", &self.theme)
                .aria_label(format!("Show {name}"))
                .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&path)));
            Some(Row::new(name, show).about(shown))
        };
        let kept = [
            folder("Conversations", crate::settings::conversations(), cx),
            folder("Datasheets", crate::settings::documents(), cx),
            Some(self.log_row(cx)),
        ];
        Group::new("Kept on this computer", kept.into_iter().flatten().collect())
    }

    /// Whether there is a log, and where.
    fn log_row(&self, cx: &mut Context<Self>) -> Row {
        let is_on = self.settings.assistant_log;
        let logs = switch("assistant log", "Log of its work", is_on, &self.theme)
            .debug_selector(|| "Log of its work".into())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.assistant_log = !is_on;
                this.save_settings_soon(cx);
                cx.notify();
            }));
        let file = crate::settings::assistant_log().filter(|file| file.is_file());
        let show = file.map(|file| {
            button("showlog", "Show in folder", &self.theme)
                .aria_label("Show the log")
                .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&file)))
        });
        let ends = div().flex().items_center().gap(px(8.)).children(show).child(logs);
        Row::new("Log of its work", ends)
            .about(LOGS)
            .found_by("debug SQLite database")
    }

    /// What holds for the open project alone.
    fn assistant_project_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        if !self.settings.assistant || self.file.is_none() {
            return vec![];
        }
        let theme = &self.theme;
        let is_private = self.assistant.is_private;
        let private = switch("private", "Keep this project private", is_private, theme)
            .debug_selector(|| "Keep this project private".into())
            .on_click(cx.listener(move |this, _, _, cx| this.keep_private(!is_private, cx)));
        let mut words = match is_private {
            true => PRIVATE.to_owned(),
            false => sent_to(self.agent_kind()),
        };
        if self.has_conversations() {
            words = format!("{words} {DELETES}");
        }
        let mut rows = vec![Row::new("Keep this project private", private).about(words)];
        if !is_private {
            let is_on = self.assistant.documents.is_web_allowed();
            let fetches = switch("web", "Fetch datasheets from the web", is_on, theme)
                .debug_selector(|| "Fetch datasheets from the web".into())
                .on_click(cx.listener(move |this, _, _, cx| this.set_web(!is_on, cx)));
            let about = format!("{} Kept on this computer, not in the project.", web(self.agent_kind()));
            rows.push(Row::new("Fetch datasheets from the web", fetches).about(about));
        }
        vec![Group::new("This project", rows)]
    }

    /// Finds out how the account stands, unless that is known or under way.
    pub(crate) fn look_for_account_once(&mut self, cx: &mut Context<Self>) {
        if matches!(self.assistant.account, super::account::Account::Unknown) {
            self.look_for_account(false, cx);
        }
    }
}
