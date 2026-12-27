//! Which model answers, and how much effort it takes. Unless the user chooses, that is up to Claude Code.

use ecad_assist::{Choice, Model, models};
use gpui::{AppContext, Context, IntoElement, Styled, Window, px};
use serde::{Deserialize, Serialize};

use crate::{
    layout::Rect,
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens},
    workspace::Workspace,
};

/// What the program calls the model it takes by itself.
const DEFAULT: &str = "default";

/// What the user has chosen, for every project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AssistantChoice {
    /// What the program knows the model by, and its name.
    model: Option<(String, String)>,
    effort: Option<String>,
}

impl AssistantChoice {
    pub(super) fn told(&self) -> Choice {
        Choice {
            model: self.model.as_ref().map(|model| model.0.clone()),
            effort: self.effort.clone(),
        }
    }

    fn in_words(&self) -> String {
        let name = self.model.as_ref().map_or("Claude", |model| &model.1);
        match &self.effort {
            None => name.to_owned(),
            Some(effort) => format!("{name}, {} effort", effort_name(effort).to_lowercase()),
        }
    }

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
    pub(super) fn model_chooser(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let words = match &self.assistant.finding_models {
            Some(_) => "Looking for models…".to_owned(),
            None => self.settings.assistant_choice.in_words(),
        };
        let button = chooser("model", "Model and effort", words, theme)
            .text_color(theme.ink3)
            .text_size(px(12.));
        opens(button, cx, |this, at, window, cx| this.open_models(at, window, cx))
    }

    /// Opens the list, once it is known. The program is asked when it is wanted for the first time.
    fn open_models(&mut self, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        if self.assistant.models.is_some() {
            return self.open_overlay(OverlayContent::Menu(self.model_lines(), None), at, window, cx);
        }
        let Some(program) = self.assistant.account.program().cloned() else {
            return;
        };
        let found = cx.background_spawn(async move { models(&program) });
        self.assistant.finding_models = Some(cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.assistant.finding_models = None;
                match found {
                    Ok(found) => {
                        this.assistant.models = Some(found);
                        this.open_models(at, window, cx);
                    }
                    Err(why) => this.flash(why, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn model_lines(&self) -> Vec<Option<MenuLine>> {
        let choice = &self.settings.assistant_choice;
        let models = self.assistant.models.iter().flatten();
        let mut lines = vec![Some(MenuLine::head("Model"))];
        lines.extend(models.clone().map(|model| {
            let chosen = model.clone();
            let line = MenuLine::new(model.name.clone(), move |this, _, cx| {
                this.choose_for_assistant(|choice| choice.choose(&chosen), cx);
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
                this.choose_for_assistant(|choice| choice.effort.clone_from(&effort), cx);
            });
            Some(line.on(is_on))
        };
        lines.extend([None, Some(MenuLine::head("Effort")), line(None)]);
        lines.extend(efforts.iter().cloned().map(|effort| line(Some(effort))));
        lines
    }

    /// It holds from the next question on.
    fn choose_for_assistant(&mut self, change: impl FnOnce(&mut AssistantChoice), cx: &mut Context<Self>) {
        change(&mut self.settings.assistant_choice);
        self.save_settings_soon(cx);
        cx.notify();
    }
}

fn effort_name(effort: &str) -> String {
    if effort == "xhigh" {
        return "Extra high".to_owned();
    }
    let mut letters = effort.chars();
    letters
        .next()
        .map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effort_goes_when_the_model_cannot_take_it() {
        let model = |value: &str, name: &str, efforts: &[&str]| Model {
            value: value.to_owned(),
            name: name.to_owned(),
            efforts: efforts.iter().map(|effort| (*effort).to_owned()).collect(),
        };
        let standard = model(DEFAULT, "Default (recommended)", &["low", "xhigh"]);
        let mut choice = AssistantChoice::default();
        assert!(choice.is_chosen(&standard) && choice.told() == Choice::default());
        assert_eq!(choice.in_words(), "Claude");
        choice.effort = Some("xhigh".to_owned());
        choice.choose(&model("opus", "Opus 5.5", &["low", "xhigh"]));
        assert_eq!(choice.in_words(), "Opus 5.5, extra high effort");
        assert_eq!(choice.told().model.as_deref(), Some("opus"));
        choice.choose(&model("haiku", "Haiku 5.5", &[]));
        assert_eq!(choice.in_words(), "Haiku 5.5");
        choice.choose(&standard);
        assert_eq!(choice, AssistantChoice::default());
    }
}
