//! What the assistant is told of a supply's decoupling, with the figures of the window.

use ecad_assist::Tools;
use gpui::TestAppContext;
use serde_json::json;

use super::tools_for;

#[gpui::test]
fn decoupling_gives_the_target_and_each_load(cx: &mut TestAppContext) {
    let (reader, ..) = tools_for(crate::simulate::tests_loops::converters(), cx);
    let asked = json!({ "what": "decoupling", "net": "+12V", "figures": { "ripple_percent": 3, "step_amps": 0.5 } });
    let answer = reader.answer("simulate", &asked).unwrap();
    // 12 V from its name · 3 % / 0.5 A.
    assert!(answer.text.contains("Target 720\u{a0}mΩ"), "{}", answer.text);
    assert!(answer.text.contains("\n- U1: highest"), "{}", answer.text);
    assert!(answer.text.contains("C1 "), "{}", answer.text);
    let refused = json!({ "what": "decoupling", "net": "+12V", "figures": { "ripple_percent": 150 } });
    assert!(reader.answer("simulate", &refused).is_err());
    let unnamed = reader.answer("simulate", &json!({ "what": "decoupling" })).unwrap_err();
    assert!(unnamed.contains("+12V"), "{unnamed}");
}
