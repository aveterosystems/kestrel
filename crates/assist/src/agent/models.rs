//! Which models the program offers. It says so when it is greeted, before anything is asked.

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use serde_json::Value;

use super::{lines, quiet};

const PATIENCE: Duration = Duration::from_secs(20);

/// A model that can be chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// What the program knows it by.
    pub value: String,
    /// "Opus 5.5".
    pub name: String,
    /// How much effort it can take, from the least on: "low" and so on.
    pub efforts: Vec<String>,
}

/// The models of the account, without the older ones. This waits for the program, which is asked nothing and sent
/// nothing of a design.
pub fn models(program: &Path) -> Result<Vec<Model>, String> {
    let mut command = Command::new(program);
    command.args(lines::usual_arguments()).arg("--no-session-persistence");
    quiet(command.current_dir(std::env::temp_dir()));
    let piped = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let unknown = || "Couldn't find out which models there are.".to_owned();
    let mut child = piped.spawn().map_err(|_| unknown())?;
    let (tell, found) = mpsc::channel();
    if let Some(output) = child.stdout.take() {
        thread::spawn(move || {
            let lines = BufReader::new(output).lines().map_while(Result::ok);
            lines
                .filter_map(|line| read(&line))
                .next()
                .map(|found| tell.send(found))
        });
    }
    let mut input = child.stdin.take();
    let greeted = input.as_mut().map(|input| writeln!(input, "{}", lines::hello()));
    let found = match greeted {
        Some(Ok(())) => found.recv_timeout(PATIENCE).map_err(|_| unknown()),
        _ => Err(unknown()),
    };
    // It has said what it was started for. If it is gone already, that is as well.
    let _ = child.kill();
    let _ = child.wait();
    found
}

/// The models, if this line is the answer to the greeting. The first one is what the program takes by itself.
fn read(line: &str) -> Option<Vec<Model>> {
    let line: Value = serde_json::from_str(line).ok()?;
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
            json!({ "type": "control_response", "response": answer }).to_string()
        };
        let found = read(&answer("hello")).unwrap();
        let found: Vec<_> = found.iter().map(|m| (m.value.as_str(), m.efforts.len())).collect();
        assert_eq!(found, [("default", 2), ("haiku", 0)]);
        assert_eq!((read(&answer("stop")), read("oh no")), (None, None));
    }
}
