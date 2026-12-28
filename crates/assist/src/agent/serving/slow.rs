//! Tools that take longer than the agent waits for one, as some wait for the user. It is told so in time, and gets the
//! result with a tool that is only for that.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use crate::{Tools, agent::protocol};

const WAIT: &str = "wait";

pub(super) struct Uses {
    tools: Arc<dyn Tools>,
    /// How long one is waited for at a time.
    patience: Duration,
    running: Mutex<Running>,
}

/// The uses that the agent was told to wait for, by number.
#[derive(Default)]
struct Running {
    last: u64,
    results: HashMap<u64, Receiver<Value>>,
}

impl Uses {
    pub fn new(tools: Arc<dyn Tools>, patience: Duration) -> Self {
        Self {
            tools,
            patience,
            running: Mutex::default(),
        }
    }

    /// The answer to a message.
    pub fn answer(&self, message: Value) -> Value {
        let id = message["id"].clone();
        let given = &message["params"];
        let mut answer = match message["method"].as_str() {
            Some("tools/call") if given["name"] == WAIT => self.go_on(&given["arguments"]["number"]),
            Some("tools/call") => self.begin(message),
            Some("tools/list") => self.list(&message),
            _ => protocol::answer(&*self.tools, &message),
        };
        answer["id"] = id;
        answer
    }

    fn list(&self, message: &Value) -> Value {
        let mut answer = protocol::answer(&*self.tools, message);
        let number = json!({ "type": "integer", "description": "The number that the other tool gave." });
        let wait = json!({
            "name": WAIT,
            "description": "Goes on waiting for another tool that said it isn't done yet, and gives its result.",
            "inputSchema": { "type": "object", "properties": { "number": number }, "required": ["number"] },
            "annotations": { "readOnlyHint": true, "destructiveHint": false },
        });
        if let Some(tools) = answer["result"]["tools"].as_array_mut() {
            tools.push(wait);
        }
        answer
    }

    fn begin(&self, message: Value) -> Value {
        let (tell, result) = mpsc::channel();
        let tools = self.tools.clone();
        thread::spawn(move || tell.send(protocol::answer(&*tools, &message)));
        let mut running = self.running();
        running.last += 1;
        let number = running.last;
        drop(running);
        self.wait(number, result)
    }

    fn go_on(&self, number: &Value) -> Value {
        let result = number
            .as_u64()
            .and_then(|number| Some((number, self.running().results.remove(&number)?)));
        match result {
            Some((number, result)) => self.wait(number, result),
            None => said("Nothing with this number is running.", true),
        }
    }

    fn wait(&self, number: u64, result: Receiver<Value>) -> Value {
        if let Ok(answer) = result.recv_timeout(self.patience) {
            return answer;
        }
        self.running().results.insert(number, result);
        let words = format!(
            "This isn't done yet. It takes long, or the user is thinking. Use the tool {WAIT} with the number {number} \
             now, and again until it gives the result. Don't answer before that, and don't use this tool again for it."
        );
        said(&words, false)
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Running> {
        // Nothing in here is left half done.
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn said(words: &str, is_error: bool) -> Value {
    let content = json!([{ "type": "text", "text": words }]);
    json!({ "jsonrpc": "2.0", "result": { "content": content, "isError": is_error } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Tool, agent::tests::Counter};

    /// Is done when it is told to be.
    struct Slow(Mutex<Receiver<()>>);

    impl Tools for Slow {
        fn list(&self) -> Vec<Tool> {
            Counter.list()
        }

        fn call(&self, _: &str, _: &Value) -> Result<String, String> {
            self.0.lock().unwrap().recv().unwrap();
            Ok("vias: 183".to_owned())
        }
    }

    #[test]
    fn a_slow_tool_gives_its_result_later_and_once() {
        let (done, waits) = mpsc::channel();
        let uses = Uses::new(Arc::new(Slow(Mutex::new(waits))), Duration::from_millis(50));
        let ask = |name: &str, arguments: Value| {
            let given = json!({ "name": name, "arguments": arguments });
            let answer = uses.answer(json!({ "id": "a", "method": "tools/call", "params": given }));
            assert_eq!(answer["id"], "a");
            let result = &answer["result"];
            (
                result["content"][0]["text"].as_str().unwrap().to_owned(),
                result["isError"] == true,
            )
        };
        let wait = || ask(WAIT, json!({ "number": 1 }));
        for told in [ask("count", json!({})), wait()] {
            assert!(told.0.contains("with the number 1 now") && !told.1, "{told:?}");
        }
        done.send(()).unwrap();
        // It may need another moment.
        let result = (0..100).map(|_| wait()).find(|told| !told.0.contains("isn't done"));
        assert_eq!(result, Some(("vias: 183".to_owned(), false)));
        assert!(wait().1, "it is given once");
        done.send(()).unwrap();
        assert_eq!(ask("count", json!({})).0, "vias: 183");
        let list = uses.answer(json!({ "id": 1, "method": "tools/list" }));
        let names: Vec<_> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| &tool["name"])
            .collect();
        assert_eq!(names, ["count", WAIT]);
    }
}
