//! Which models Codex offers.

use std::{path::Path, process::Command};

use serde_json::{Value, json};

use super::lines;
use crate::agent::{DEFAULT, Model, ask_once, soon};

const MODELS: &str = "models";

pub(in crate::agent) fn models(program: &Path) -> Option<Vec<Model>> {
    let mut command = Command::new(program);
    command.arg(lines::SERVER);
    let list = lines::request(MODELS, "model/list", &json!({}));
    ask_once(command, &[lines::hello(), lines::greeted(), list], soon, read)
}

/// The models, if this line is the answer. The one it takes by itself comes first, as the user's own setup may name it.
fn read(line: &Value) -> Option<Vec<Model>> {
    let all = Some(line).filter(|line| line["id"] == MODELS)?["result"]["data"].as_array()?;
    let shown = || all.iter().filter(|one| one["hidden"] != true);
    let usual = shown().find(|one| one["isDefault"] == true).and_then(model);
    let usual = usual.map(|model| Model {
        value: DEFAULT.to_owned(),
        name: "Default (recommended)".to_owned(),
        ..model
    });
    Some(usual.into_iter().chain(shown().filter_map(model)).collect())
}

fn model(one: &Value) -> Option<Model> {
    let text = |key: &str| Some(one[key].as_str()?.to_owned());
    let efforts = one["supportedReasoningEfforts"].as_array().into_iter().flatten();
    let efforts = efforts.filter_map(|level| Some(level["reasoningEffort"].as_str()?.to_owned()));
    Some(Model {
        value: text("model")?,
        name: text("displayName")?,
        efforts: efforts.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_model_comes_first_and_hidden_ones_stay_out() {
        let efforts = json!([{ "reasoningEffort": "low" }, { "reasoningEffort": "high" }]);
        let one = |model: &str, name: &str, usual: bool, hidden: bool| {
            json!({ "model": model, "displayName": name, "isDefault": usual, "hidden": hidden,
                    "supportedReasoningEfforts": efforts })
        };
        let all = [
            one("a", "A", false, false),
            one("b", "B", true, false),
            one("c", "C", false, true),
        ];
        let found = read(&json!({ "id": "models", "result": { "data": all } })).unwrap();
        let values: Vec<_> = found.iter().map(|model| model.value.as_str()).collect();
        assert_eq!(values, [DEFAULT, "a", "b"]);
        assert_eq!(found[0].efforts, ["low", "high"]);
        assert_eq!(read(&json!({ "id": "hello", "result": {} })), None);
    }
}
