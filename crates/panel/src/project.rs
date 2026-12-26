//! The project file beside a panel: the board's own, with every net class pattern and net given to a class repeated
//! for the renamed nets of each copy, so that the panel keeps the board's rules.

use serde_json::{Map, Value};

use crate::rename::prefix;

/// The text of the panel's project file, from that of the board's. `copies` is how many copies the panel has.
// shortcut: custom rules in a `.kicad_dru` that name nets do not follow the renamed nets; rename them too once a
// board that needs it is panelled
pub fn project(board: &str, copies: usize) -> Result<String, String> {
    let mut all: Value = serde_json::from_str(board).map_err(|e| format!("The project file cannot be read: {e}."))?;
    if let Some(nets) = all.get_mut("net_settings").and_then(Value::as_object_mut) {
        repeat_patterns(nets, copies);
        repeat_assignments(nets, copies);
    }
    serde_json::to_string_pretty(&all).map_err(|e| e.to_string())
}

fn repeat_patterns(nets: &mut Map<String, Value>, copies: usize) {
    let Some(patterns) = nets.get_mut("netclass_patterns").and_then(Value::as_array_mut) else {
        return;
    };
    let mut more = vec![];
    for copy in 0..copies {
        for pattern in patterns.iter() {
            let Some(text) = pattern.get("pattern").and_then(Value::as_str) else {
                continue;
            };
            let mut one = pattern.clone();
            one["pattern"] = Value::String(format!("{}{text}", prefix(copy)));
            more.push(one);
        }
    }
    patterns.extend(more);
}

fn repeat_assignments(nets: &mut Map<String, Value>, copies: usize) {
    let Some(given) = nets.get_mut("netclass_assignments").and_then(Value::as_object_mut) else {
        return;
    };
    let mut more = vec![];
    for copy in 0..copies {
        more.extend(
            given
                .iter()
                .map(|(net, class)| (format!("{}{net}", prefix(copy)), class.clone())),
        );
    }
    given.extend(more);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_classes_follow_the_renamed_nets() {
        let board = r#"{"net_settings": {"netclass_patterns": [{"netclass": "power", "pattern": "GND"}],
            "netclass_assignments": {"VCC": "power"}}, "board": {"x": 1}}"#;
        let panel: Value = serde_json::from_str(&project(board, 2).unwrap()).unwrap();
        let patterns: Vec<&str> = panel["net_settings"]["netclass_patterns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["pattern"].as_str().unwrap())
            .collect();
        assert_eq!(patterns, ["GND", "Board_1-GND", "Board_2-GND"]);
        assert_eq!(panel["net_settings"]["netclass_assignments"]["Board_2-VCC"], "power");
        assert_eq!(panel["board"]["x"], 1);
        assert!(project("{", 1).is_err());
    }
}
