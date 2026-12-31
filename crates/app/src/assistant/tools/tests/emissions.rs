//! What the assistant is told of emissions, with the figures of the window.

use ecad_assist::Tools;
use gpui::TestAppContext;
use serde_json::json;

use super::tools_for;

#[gpui::test]
fn emissions_rank_the_sources_against_the_limit(cx: &mut TestAppContext) {
    let (reader, ..) = tools_for(crate::simulate::tests_loops::converters(), cx);
    let answer = reader.answer("simulate", &json!({ "what": "emissions" })).unwrap();
    // The loop with the capacitor further away comes first.
    let first = answer.text.find("\n- U2 loop: ").unwrap();
    let second = answer.text.find("\n- U1 loop: ").unwrap();
    assert!(first < second, "{}", answer.text);
    assert!(
        answer.text.contains("CISPR") || answer.text.contains("dB at "),
        "{}",
        answer.text
    );
    // Its loop lies level, so it radiates the most along the board.
    let line = answer.text.lines().find(|l| l.starts_with("- U2 loop: ")).unwrap();
    assert!(
        line.contains("dBµA/m at 3") && line.contains(", 5.00 mm over the top"),
        "{line}"
    );
    assert!(line.ends_with("pattern axis straight up"), "{line}");
    // Another current for one source counts for that source.
    let louder = json!({ "what": "emissions", "figures": { "source": "U2 loop", "amps": 2.0 } });
    let louder = reader.answer("simulate", &louder).unwrap();
    assert!(louder.text.contains("2.000 A"), "{}", louder.text);
    for refused in [
        json!({ "standard": "mil" }),
        json!({ "metres": 5 }),
        json!({ "source": "U2", "duty_percent": 150 }),
    ] {
        let asked = json!({ "what": "emissions", "figures": refused });
        assert!(reader.answer("simulate", &asked).is_err(), "{asked}");
    }
}
