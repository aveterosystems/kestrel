//! Which models Claude Code offers. It says so when it is greeted.

use std::{path::Path, process::Command};

use serde_json::Value;

use super::lines;
use crate::agent::{Model, ask_once, soon};

pub(in crate::agent) fn models(program: &Path) -> Option<Vec<Model>> {
    let mut command = Command::new(program);
    command.args(lines::usual_arguments()).arg("--no-session-persistence");
    ask_once(command, &[lines::hello()], soon, read)
}

/// The models, if this line is the answer to the greeting. The first one is what the program takes by itself.
fn read(line: &Value) -> Option<Vec<Model>> {
    let answer = Some(&line["response"]).filter(|answer| answer["request_id"] == "hello")?;
    let all = answer["response"]["models"].as_array()?;
    Some(
        all.iter()
            .filter(|one| one["overflow"] != true)
            .filter_map(model)
            .collect(),
    )
}

fn model(one: &Value) -> Option<Model> {
    let text = |key: &str| Some(one[key].as_str()?.to_owned());
    let efforts = one["supportedEffortLevels"].as_array();
    let efforts = efforts
        .into_iter()
        .flatten()
        .filter_map(|level| Some(level.as_str()?.to_owned()));
    Some(Model {
        value: text("value")?,
        name: text("displayName")?,
        efforts: efforts.collect(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn models_are_read_from_the_answer_to_the_greeting() {
        let models = json!([
            { "value": "default", "displayName": "Default (recommended)", "supportedEffortLevels": ["low", "high"] },
            { "value": "haiku", "displayName": "Haiku 5.5" },
            { "value": "claude-opus-4-6", "displayName": "Opus 4.6", "overflow": true },
            { "displayName": "Nameless" },
        ]);
        let answer = |id: &str| {
            let answer = json!({ "subtype": "success", "request_id": id, "response": { "models": models } });
            json!({ "type": "control_response", "response": answer })
        };
        let found = read(&answer("hello")).unwrap();
        let found: Vec<_> = found.iter().map(|m| (m.value.as_str(), m.efforts.len())).collect();
        assert_eq!(found, [("default", 2), ("haiku", 0)]);
        assert_eq!(read(&answer("stop")), None);
    }
}
