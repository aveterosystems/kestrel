//! Which models of Google's Antigravity offers. It has some of other makers too, which have programs of their own.

use std::{path::Path, process::Command};

use serde_json::Value;

use super::lines::{self, EFFORT, MODEL};
use crate::{
    agent::{DEFAULT, Model, ask_once, soon},
    home::Home,
};

/// From the least on, as it lists them in no order.
const EFFORTS: [&str; 5] = ["minimal", "low", "medium", "high", "xhigh"];

pub(in crate::agent) fn models(program: &Path, home: &Home) -> Option<Vec<Model>> {
    let ask = [lines::hello(), lines::bare_session(&home.work())];
    let mut command = Command::new(program);
    home.converse(&mut command);
    ask_once(command, &ask, soon, read)
}

/// The name of the model that answers in the conversation that has begun: the one that is chosen, or its usual one.
pub(super) fn name_of(conversation: &Value, chosen: Option<&str>) -> Option<String> {
    let models = option(conversation, MODEL)?;
    let value = chosen.or(models["currentValue"].as_str())?;
    let model = models["options"].as_array()?.iter().find(|one| one["value"] == value)?;
    model["name"].as_str().map(str::to_owned)
}

/// Something that can be chosen for a conversation.
fn option<'a>(conversation: &'a Value, id: &str) -> Option<&'a Value> {
    conversation["configOptions"]
        .as_array()?
        .iter()
        .find(|one| one["id"] == id)
}

/// The models, if this line is the answer. The one it takes by itself comes first.
fn read(line: &Value) -> Option<Vec<Model>> {
    let result = Some(line).filter(|line| line["id"] == lines::SESSION)?.get("result")?;
    let (models, levels) = (option(result, MODEL)?, option(result, EFFORT));
    // Each model stands there once for each effort it can take: "gemini-4-neon-high".
    let each: Vec<&str> = result["models"]["availableModels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one["modelId"].as_str())
        .collect();
    let named = |level: &&&str| {
        let levels = levels.and_then(|levels| levels["options"].as_array());
        levels.is_some_and(|levels| levels.iter().any(|one| one["value"] == **level))
    };
    let model = |one: &Value| {
        // An orchestrator hands its work to others, which is a tool of its own that it doesn't get here.
        let is_offered = |value: &&str| value.starts_with("gemini-") && !value.contains("orchestrator");
        let value = one["value"].as_str().filter(is_offered)?;
        let takes = |level: &&&str| each.contains(&format!("{value}-{level}").as_str());
        let efforts = EFFORTS.iter().filter(named).filter(takes);
        Some(Model {
            value: value.to_owned(),
            name: one["name"].as_str()?.to_owned(),
            efforts: efforts.map(|level| (*level).to_owned()).collect(),
        })
    };
    let all: Vec<Model> = models["options"].as_array()?.iter().filter_map(model).collect();
    let usual = all.iter().find(|one| models["currentValue"] == one.value.as_str());
    let usual = usual.map(|model| Model {
        value: DEFAULT.to_owned(),
        name: "Default (recommended)".to_owned(),
        ..model.clone()
    });
    Some(usual.into_iter().chain(all).collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_googles_models_are_offered_with_what_each_can_take() {
        let choice = |value: &str, name: &str| json!({ "value": value, "name": name });
        let models = [
            choice("claude-x", "X"),
            choice("gemini-a", "Gemini A"),
            choice("gemini-b", "Gemini B"),
            choice("gemini-pro-orchestrator", "Orchestrator"),
        ];
        let levels = ["high", "low", "medium"].map(|level| choice(level, level));
        let each = ["gemini-a-high", "gemini-a-low", "gemini-b-medium", "claude-x-low"];
        let each = each.map(|id| json!({ "modelId": id }));
        let answer = json!({ "id": "session", "result": {
            "configOptions": [
                { "id": "model", "currentValue": "gemini-b", "options": models },
                { "id": "thought_level", "options": levels },
            ],
            "models": { "availableModels": each },
        }});
        let found = read(&answer).unwrap();
        let all: Vec<_> = found
            .iter()
            .map(|one| (one.value.as_str(), one.efforts.join(" ")))
            .collect();
        let wanted = [(DEFAULT, "medium"), ("gemini-a", "low high"), ("gemini-b", "medium")];
        assert_eq!(all, wanted.map(|(value, efforts)| (value, efforts.to_owned())));
        assert_eq!(read(&json!({ "id": "session", "error": {} })), None);
        let name = |chosen| name_of(&answer["result"], chosen);
        assert_eq!(name(None).as_deref(), Some("Gemini B"));
        assert_eq!(name(Some("gemini-a")).as_deref(), Some("Gemini A"));
        assert_eq!(name(Some("gone")), None);
    }
}
