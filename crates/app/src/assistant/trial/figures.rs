//! What a trial took: tokens and cost as Claude Code reports them, and the calls to each tool, counted here.

use std::{
    collections::BTreeMap,
    fmt::Write,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use ecad_assist::{Answer, Spent, Tool, Tools};
use serde_json::Value;

/// All calls to one tool.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Calls {
    count: usize,
    failed: usize,
    /// Calls at the same time each count in full.
    took: Duration,
    /// Letters it was given, as JSON.
    given: usize,
    /// Letters it answered.
    answered: usize,
    pictures: usize,
}

/// Counts the calls to the tools it passes on.
pub(super) struct Counted {
    tools: Arc<dyn Tools>,
    calls: Mutex<BTreeMap<String, Calls>>,
}

impl Counted {
    pub fn new(tools: Arc<dyn Tools>) -> Self {
        let calls = Mutex::default();
        Self { tools, calls }
    }

    pub fn calls(&self) -> BTreeMap<String, Calls> {
        self.calls.lock().unwrap().clone()
    }
}

impl Tools for Counted {
    fn list(&self) -> Vec<Tool> {
        self.tools.list()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        let began = Instant::now();
        let answer = self.tools.answer(name, given);
        let took = began.elapsed();
        let mut all = self.calls.lock().unwrap();
        let calls = all.entry(name.to_owned()).or_default();
        calls.count += 1;
        calls.failed += usize::from(answer.is_err());
        calls.took += took;
        calls.given += given.to_string().chars().count();
        calls.answered += answer
            .as_ref()
            .map_or_else(|why| why, |answer| &answer.text)
            .chars()
            .count();
        calls.pictures += answer.as_ref().map_or(0, |answer| answer.pictures.len());
        answer
    }
}

/// Columns divided by tabs, a head over each of the three parts. The first column says which part a line is of.
pub(super) fn table(took: Duration, spent: &[Spent], calls: &BTreeMap<String, Calls>) -> String {
    let mut out = format!("run\tseconds\nrun\t{:.1}\n", took.as_secs_f64());
    out += "model\tname\tinput\toutput\tcache_read\tcache_write\tdollars\n";
    for of in spent {
        let tokens = [of.input, of.output, of.cache_read, of.cache_write].map(|count| count.to_string());
        let _ = writeln!(out, "model\t{}\t{}\t{:.4}", of.model, tokens.join("\t"), of.dollars);
    }
    out += "tool\tname\tcalls\tfailed\tseconds\tgiven\tanswered\tpictures\n";
    for (name, of) in calls {
        let (count, failed, seconds) = (of.count, of.failed, of.took.as_secs_f64());
        let sizes = format!("{}\t{}\t{}", of.given, of.answered, of.pictures);
        let _ = writeln!(out, "tool\t{name}\t{count}\t{failed}\t{seconds:.2}\t{sizes}");
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    struct Echo;

    impl Tools for Echo {
        fn list(&self) -> Vec<Tool> {
            Vec::new()
        }

        fn call(&self, _: &str, given: &Value) -> Result<String, String> {
            given.as_str().map(str::to_owned).ok_or("no µ".to_owned())
        }
    }

    #[test]
    fn calls_are_added_up_by_tool() {
        let counted = Counted::new(Arc::new(Echo));
        assert_eq!(counted.call("b", &json!("four")), Ok("four".to_owned()));
        assert_eq!(counted.call("b", &json!(7)), Err("no µ".to_owned()));
        assert_eq!(counted.call("a", &json!("")), Ok(String::new()));
        let mut calls = counted.calls();
        for of in calls.values_mut() {
            of.took = Duration::from_millis(1250);
        }
        let spent = Spent {
            model: "claude-opus-5-5".to_owned(),
            input: 6,
            output: 9,
            cache_read: 12_801,
            cache_write: 12_812,
            dollars: 0.1052602,
        };
        let wanted = "run\tseconds\nrun\t61.5\n\
            model\tname\tinput\toutput\tcache_read\tcache_write\tdollars\n\
            model\tclaude-opus-5-5\t6\t9\t12801\t12812\t0.1053\n\
            tool\tname\tcalls\tfailed\tseconds\tgiven\tanswered\tpictures\n\
            tool\ta\t1\t0\t1.25\t2\t0\t0\n\
            tool\tb\t2\t1\t1.25\t7\t8\t0\n";
        assert_eq!(table(Duration::from_millis(61_500), &[spent], &calls), wanted);
    }
}
