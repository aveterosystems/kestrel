//! Which component classes a project gives to parts by what they are and where, instead of one by one.
//!
//! Ported from KiCad's `common/project/component_class_settings.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::ClassRule;
use serde_json::Value;

/// What the project's `component_class_settings` say.
pub(super) fn class_rules(settings: &Value) -> Vec<ClassRule> {
    let all = settings["assignments"].as_array().into_iter().flatten();
    all.filter_map(class_rule).collect()
}

fn class_rule(assignment: &Value) -> Option<ClassRule> {
    let conditions = assignment["conditions"].as_object().into_iter().flatten();
    let conditions: Vec<String> = conditions.filter_map(|(kind, of)| condition(kind, of)).collect();
    let all = assignment["conditions_operator"].as_str() == Some("ALL");
    Some(ClassRule {
        class: assignment["component_class"].as_str()?.into(),
        condition: conditions.join(if all { " && " } else { " || " }).into(),
    })
}

/// `None` when it leaves out nothing.
fn condition(kind: &str, of: &Value) -> Option<String> {
    let word = |key: &str| of[key].as_str().map_or("", str::trim);
    let value = Some(word("primary")).filter(|value| !value.is_empty())?;
    // A second one of the same kind has a number after it.
    Some(match kind.split('-').next()? {
        "REFERENCE" => {
            let one = |reference: &str| format!("A.Reference == '{reference}'");
            format!("({})", value.split(',').map(one).collect::<Vec<_>>().join(" || "))
        }
        "FOOTPRINT" => format!("(A.Library_Link == '{value}')"),
        "SIDE" if value == "Any" => return None,
        "SIDE" => format!("(A.Layer == '{}')", if value == "Front" { "F.Cu" } else { "B.Cu" }),
        "ROTATION" => format!("(A.Orientation == {} deg)", value.parse::<i32>().ok()?),
        "FOOTPRINT_FIELD" if word("secondary").is_empty() => return None,
        "FOOTPRINT_FIELD" => format!("(A.getField('{value}') == '{}')", word("secondary")),
        "SHEET_NAME" => format!("(A.memberOfSheet('{value}'))"),
        "CUSTOM" => format!("({value})"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_become_those_of_rules() {
        let project = serde_json::json!({"assignments": [
            {"component_class": "Tall", "conditions_operator": "ALL", "conditions": {
                "REFERENCE": {"primary": " C1,C2 "}, "ROTATION": {"primary": "Any"}, "SIDE": {"primary": "Front"}}},
            {"component_class": "Hot", "conditions_operator": "ANY", "conditions": {
                "CUSTOM": {"primary": "A.Locked"}, "FOOTPRINT_FIELD": {"primary": "Power", "secondary": "5W"}}},
            {"component_class": "All", "conditions_operator": "ALL"},
        ]});
        let found = class_rules(&project);
        let found: Vec<_> = found.iter().map(|rule| (&*rule.class, &*rule.condition)).collect();
        assert_eq!(
            found,
            [
                (
                    "Tall",
                    "(A.Reference == 'C1' || A.Reference == 'C2') && (A.Layer == 'F.Cu')"
                ),
                ("Hot", "(A.Locked) || (A.getField('Power') == '5W')"),
                ("All", ""),
            ]
        );
    }
}
