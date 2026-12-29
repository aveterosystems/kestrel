//! Which agent and which of its models answers, and how much effort it takes. Unless the user chooses, the model is up
//! to the agent.

use ecad_assist::{Choice, DEFAULT, Kind, Model, models};
use gpui::{AppContext, Context, FocusHandle, IntoElement, ParentElement, Styled, Window, div, px};
use serde::{Deserialize, Serialize};

use super::{
    account::{Account, home},
    conversation::{Answerer, effort_name, logo},
};
use crate::{
    layout::Rect,
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens},
    workspace::Workspace,
};

/// What the user has chosen, for every project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AssistantChoice {
    agent: Kind,
    /// Beside the agent and not under a name, as it was before there was another.
    #[serde(flatten)]
    claude: ModelChoice,
    codex: ModelChoice,
    gemini: ModelChoice,
}

/// What is chosen for one agent. It stays while another is used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ModelChoice {
    /// What the program knows the model by, and its name.
    model: Option<(String, String)>,
    effort: Option<String>,
}

impl AssistantChoice {
    pub(super) fn told(&self) -> Choice {
        let of = self.of_agent();
        Choice {
            model: of.model.as_ref().map(|model| model.0.clone()),
            effort: of.effort.clone(),
        }
    }

    fn of_agent(&self) -> &ModelChoice {
        match self.agent {
            Kind::Claude => &self.claude,
            Kind::Codex => &self.codex,
            Kind::Gemini => &self.gemini,
        }
    }

    fn of_agent_mut(&mut self) -> &mut ModelChoice {
        match self.agent {
            Kind::Claude => &mut self.claude,
            Kind::Codex => &mut self.codex,
            Kind::Gemini => &mut self.gemini,
        }
    }

    /// The agent says what the model it was asked for with `asked` is called now. A choice such as "opus" goes over to
    /// each newer one, and its name with it. True if it was called something else.
    pub(super) fn called(&mut self, asked: &Choice, name: &str) -> bool {
        let of = self.of_agent_mut();
        match &mut of.model {
            Some((value, old)) if Some(&*value) == asked.model.as_ref() && old != name => {
                name.clone_into(old);
                true
            }
            _ => false,
        }
    }

    /// Who answers the next question, as far as that is chosen.
    pub(super) fn answerer(&self) -> Answerer {
        let of = self.of_agent();
        Answerer {
            kind: self.agent,
            model: of.model.as_ref().map(|model| model.1.clone()),
            effort: of.effort.clone(),
        }
    }

    fn in_words(&self) -> String {
        self.answerer().with_effort()
    }
}

impl ModelChoice {
    /// The effort stays if the model can take as much.
    fn choose(&mut self, model: &Model) {
        self.model = (model.value != DEFAULT).then(|| (model.value.clone(), model.name.clone()));
        self.effort = self.effort.take().filter(|effort| model.efforts.contains(effort));
    }

    fn is_chosen(&self, model: &Model) -> bool {
        let chosen = self.model.as_ref().map_or(DEFAULT, |chosen| &chosen.0);
        chosen == model.value
    }
}

impl Workspace {
    /// The agent that the next question goes to.
    pub(super) fn agent_kind(&self) -> Kind {
        self.settings.assistant_choice.agent
    }

    /// Has another agent answer from the next question on, and finds out how it stands.
    pub(super) fn choose_agent(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.turn_to_agent(kind, cx) {
            self.look_for_account(false, cx);
        }
    }

    /// The other one is told what was said so far. This does nothing in the middle of an answer.
    pub(super) fn turn_to_agent(&mut self, kind: Kind, cx: &mut Context<Self>) -> bool {
        if kind == self.agent_kind() {
            return false;
        }
        if self.assistant.talk.is_busy() {
            self.flash("Wait for the answer or stop it, then choose another agent.", cx);
            return false;
        }
        let assistant = &mut self.assistant;
        assistant.agent = None;
        assistant.account = Account::Unknown;
        (assistant.models, assistant.finding_models, assistant.not_mended) = (None, None, None);
        assistant.kept.lose_session();
        self.choose_for_assistant(|choice| choice.agent = kind, cx);
        true
    }

    pub(super) fn model_chooser(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let words = match &self.assistant.finding_models {
            Some(_) => "Looking for models…".to_owned(),
            None => self.settings.assistant_choice.in_words(),
        };
        let button = chooser("model", "Model and effort", words, theme)
            .text_color(theme.ink3)
            .text_size(px(12.));
        let button = opens(button, cx, |this, at, window, cx| this.open_models(at, window, cx));
        let mark = logo(self.agent_kind(), theme);
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(mark)
            .child(button)
    }

    /// Opens the list, once it is known. The program is asked when it is wanted for the first time.
    fn open_models(&mut self, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        if self.assistant.models.is_some() {
            return self.open_overlay(OverlayContent::Menu(self.model_lines(), None), at, window, cx);
        }
        let Some(program) = self.assistant.account.program().cloned() else {
            return;
        };
        let (kind, focus) = (self.agent_kind(), window.focused(cx));
        let found = cx.background_spawn(async move { models(kind, &program, home(kind).as_deref()) });
        self.assistant.finding_models = Some(cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.assistant.finding_models = None;
                match found {
                    Ok(found) => this.open_found(found, focus.as_ref(), at, window, cx),
                    Err(why) => this.flash(why, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Whoever has gone on to something else since asking isn't interrupted by a menu.
    fn open_found(
        &mut self,
        found: Vec<Model>,
        focus: Option<&FocusHandle>,
        at: Rect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = self.settings.assistant_choice.told();
        if let Some(model) = found.iter().find(|model| Some(&model.value) == asked.model.as_ref()) {
            self.name_model(&asked, &model.name.clone(), cx);
        }
        self.assistant.models = Some(found);
        if window.focused(cx).as_ref() == focus {
            self.open_models(at, window, cx);
        }
    }

    fn model_lines(&self) -> Vec<Option<MenuLine>> {
        let choice = self.settings.assistant_choice.of_agent();
        let models = self.assistant.models.iter().flatten();
        let agent = |kind: Kind| {
            let line = MenuLine::new(kind.name(), move |this, _, cx| this.choose_agent(kind, cx));
            Some(line.on(kind == self.agent_kind()))
        };
        let mut lines = vec![Some(MenuLine::head("Agent"))];
        lines.extend(Kind::ALL.map(agent));
        lines.extend([None, Some(MenuLine::head("Model"))]);
        lines.extend(models.clone().map(|model| {
            let chosen = model.clone();
            let line = MenuLine::new(model.name.clone(), move |this, _, cx| {
                this.choose_for_assistant(|choice| choice.of_agent_mut().choose(&chosen), cx);
            });
            Some(line.on(choice.is_chosen(model)))
        }));
        let efforts = models.into_iter().find(|model| choice.is_chosen(model));
        let efforts = efforts.map_or(&[][..], |model| &model.efforts);
        if efforts.is_empty() {
            return lines;
        }
        let line = |effort: Option<String>| {
            let name = effort.as_deref().map_or("Default".to_owned(), effort_name);
            let is_on = choice.effort == effort;
            let line = MenuLine::new(name, move |this, _, cx| {
                this.choose_for_assistant(|choice| choice.of_agent_mut().effort.clone_from(&effort), cx);
            });
            Some(line.on(is_on))
        };
        lines.extend([None, Some(MenuLine::head("Effort")), line(None)]);
        lines.extend(efforts.iter().cloned().map(|effort| line(Some(effort))));
        lines
    }

    /// Shows the name that a model has now, also the next time the program is opened.
    pub(super) fn name_model(&mut self, asked: &Choice, name: &str, cx: &mut Context<Self>) {
        if self.settings.assistant_choice.called(asked, name) {
            self.save_settings_soon(cx);
            cx.notify();
        }
    }

    /// It holds from the next question on.
    fn choose_for_assistant(&mut self, change: impl FnOnce(&mut AssistantChoice), cx: &mut Context<Self>) {
        change(&mut self.settings.assistant_choice);
        self.save_settings_soon(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use ecad_assist::{Event, Failure};

    use super::{
        super::{
            asking::Heard,
            conversation::What,
            tests::{ask, talk},
        },
        *,
    };

    #[test]
    fn an_effort_goes_when_the_model_cannot_take_it() {
        let model = |value: &str, name: &str, efforts: &[&str]| Model {
            value: value.to_owned(),
            name: name.to_owned(),
            efforts: efforts.iter().map(|effort| (*effort).to_owned()).collect(),
        };
        let standard = model(DEFAULT, "Default (recommended)", &["low", "xhigh"]);
        let mut choice = AssistantChoice::default();
        assert!(choice.claude.is_chosen(&standard) && choice.told() == Choice::default());
        assert_eq!(choice.in_words(), "Claude");
        choice.claude.effort = Some("xhigh".to_owned());
        choice.claude.choose(&model("opus", "Opus 5.5", &["low", "xhigh"]));
        assert_eq!(choice.in_words(), "Opus 5.5, extra high effort");
        assert_eq!(choice.told().model.as_deref(), Some("opus"));
        choice.claude.choose(&model("haiku", "Haiku 5.5", &[]));
        assert_eq!(choice.in_words(), "Haiku 5.5");
        choice.claude.choose(&standard);
        assert_eq!(choice, AssistantChoice::default());
    }

    #[test]
    fn a_choice_takes_the_name_of_the_newer_model_it_stands_for() {
        let old = r#"{"model":["opus","Opus 5.5"],"effort":"medium"}"#;
        let mut choice: AssistantChoice = serde_json::from_str(old).unwrap();
        let asked = choice.told();
        assert!(choice.called(&asked, "Opus 5.6"));
        assert_eq!(choice.in_words(), "Opus 5.6, medium effort");
        assert_eq!(choice.told(), asked, "it is still the same choice");
        assert!(!choice.called(&asked, "Opus 5.6"), "nothing new to write down");
        // The answer under way is from the one before, and says nothing about what was chosen since.
        choice.claude.model = Some(("haiku".to_owned(), "Haiku 5.5".to_owned()));
        assert!(!choice.called(&asked, "Opus 5.6"));
        assert_eq!(choice.in_words(), "Haiku 5.5, medium effort");
        let mut left_open = AssistantChoice::default();
        assert!(
            !left_open.called(&Choice::default(), "Opus 5.6"),
            "that is up to the agent"
        );
    }

    #[test]
    fn each_agent_has_a_choice_of_its_own() {
        // As it was written before there was a second one.
        let old = r#"{"model":["opus","Opus 5.5"],"effort":"low"}"#;
        let mut choice: AssistantChoice = serde_json::from_str(old).unwrap();
        assert_eq!(choice.in_words(), "Opus 5.5, low effort");
        choice.agent = Kind::Codex;
        assert_eq!(
            (choice.in_words(), choice.told()),
            ("Codex".to_owned(), Choice::default())
        );
        choice.of_agent_mut().effort = Some("high".to_owned());
        let again: AssistantChoice = serde_json::from_str(&serde_json::to_string(&choice).unwrap()).unwrap();
        assert_eq!(again, choice);
        choice.agent = Kind::Gemini;
        assert_eq!(choice.in_words(), "Gemini");
        choice.agent = Kind::Claude;
        assert_eq!(choice.in_words(), "Opus 5.5, low effort");
    }

    #[gpui::test]
    fn another_agent_takes_over_between_two_answers(cx: &mut gpui::TestAppContext) {
        let (view, cx) = talk(cx);
        view.update(cx, |this, cx| {
            ask(this, "Why?", cx);
            assert!(!this.turn_to_agent(Kind::Codex, cx), "it is answering");
            let limit = Failure::Limit { ends: None };
            this.hear_from_agent(Heard::Agent(Event::Failed(limit)), cx);
            assert!(this.turn_to_agent(Kind::Codex, cx));
            assert_eq!(this.agent_kind(), Kind::Codex);
            // It is looked for anew, and has nothing of the other one's copy.
            assert!(!this.can_ask() && !this.assistant.kept.has_session());
            // What went wrong before still has the name of whom it went wrong for.
            let last = this.assistant.talk.items.last().map(|item| &item.what);
            assert!(matches!(last, Some(What::Failure(Kind::Claude, _))));
            assert!(!this.turn_to_agent(Kind::Codex, cx), "it is chosen already");
        });
    }

    #[gpui::test]
    fn a_late_list_of_models_opens_only_for_whoever_still_waits(cx: &mut gpui::TestAppContext) {
        let (view, cx) = talk(cx);
        let at = Rect::new(0., 0., 10., 10.);
        let is_menu = |this: &Workspace| {
            let overlay = this.overlay.as_ref().filter(|overlay| overlay.closing.is_none());
            overlay.is_some_and(|overlay| matches!(overlay.what, OverlayContent::Menu(..)))
        };
        view.update_in(cx, |this, window, cx| {
            let before = window.focused(cx);
            this.open_settings(None, window, cx);
            this.open_found(Vec::new(), before.as_ref(), at, window, cx);
            assert!(!is_menu(this) && this.assistant.models.is_some());
            // The same button is in Settings.
            let there = window.focused(cx);
            this.open_found(Vec::new(), there.as_ref(), at, window, cx);
            assert!(is_menu(this));
        });
    }
}
