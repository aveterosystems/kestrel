//! The via rules of a board as the project's own file has them: what each kind of via gets, how deep it may be for
//! its width, whether vias may be in pads, and how many microvias may stand on each other.

use ecad_model::{Cover, KindRules, ViaInPad, ViaRules};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where they are in the file.
pub(super) const KEY: &str = "via_rules";

/// The kinds by the names the file gives them, in the order of [`ViaRules::kinds`].
const KINDS: [&str; 4] = ["through", "blind", "buried", "microvia"];

#[derive(Serialize, Deserialize, Default)]
struct File {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_pad: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stacked_microvias: Option<u8>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    kinds: serde_json::Map<String, Value>,
}

#[derive(Serialize, Deserialize, Default, PartialEq)]
struct Kind {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aspect_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "is_unsaid")]
    tented: [Option<bool>; 2],
    #[serde(default, skip_serializing_if = "is_unsaid")]
    covered: [Option<bool>; 2],
    #[serde(default, skip_serializing_if = "is_unsaid")]
    plugged: [Option<bool>; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    capped: Option<bool>,
}

/// The rules in what the file holds. What cannot be read is as KiCad would have it.
pub(super) fn read(value: Option<&Value>) -> ViaRules {
    let file = value
        .and_then(|value| File::deserialize(value).ok())
        .unwrap_or_default();
    let mut rules = ViaRules {
        in_pad: match file.in_pad.as_deref() {
            Some("filled_and_capped") => ViaInPad::FilledAndCapped,
            Some("refused") => ViaInPad::Refused,
            _ => ViaInPad::Allowed,
        },
        stacked_microvias: file.stacked_microvias.filter(|most| *most > 0),
        ..ViaRules::default()
    };
    for (rules, name) in rules.kinds.iter_mut().zip(KINDS) {
        let kind = file.kinds.get(name).and_then(|value| Kind::deserialize(value).ok());
        *rules = kind.map(of_file).unwrap_or_default();
    }
    rules
}

/// What the file is to hold. `None` when the rules are as KiCad would have them.
pub(super) fn value(rules: &ViaRules) -> Result<Option<Value>, String> {
    if *rules == ViaRules::default() {
        return Ok(None);
    }
    let in_pad = match rules.in_pad {
        ViaInPad::Allowed => None,
        ViaInPad::FilledAndCapped => Some("filled_and_capped".into()),
        ViaInPad::Refused => Some("refused".into()),
    };
    let mut kinds = serde_json::Map::new();
    for (rules, name) in rules.kinds.iter().zip(KINDS) {
        let kind = to_file(rules);
        if kind != Kind::default() {
            kinds.insert(name.into(), serde_json::to_value(kind).map_err(|e| e.to_string())?);
        }
    }
    let file = File {
        in_pad,
        stacked_microvias: rules.stacked_microvias,
        kinds,
    };
    serde_json::to_value(file).map(Some).map_err(|e| e.to_string())
}

fn of_file(kind: Kind) -> KindRules {
    KindRules {
        cover: Cover {
            tented: kind.tented,
            covered: kind.covered,
            plugged: kind.plugged,
            filled: kind.filled,
            capped: kind.capped,
        },
        aspect_ratio: kind.aspect_ratio.filter(|ratio| *ratio > 0.0 && *ratio <= 100.0),
    }
}

fn to_file(rules: &KindRules) -> Kind {
    let cover = rules.cover;
    Kind {
        aspect_ratio: rules.aspect_ratio,
        tented: cover.tented,
        covered: cover.covered,
        plugged: cover.plugged,
        filled: cover.filled,
        capped: cover.capped,
    }
}

fn is_unsaid(pair: &[Option<bool>; 2]) -> bool {
    *pair == [None, None]
}

#[cfg(test)]
mod tests {
    use ecad_model::ViaKind;

    use super::*;

    #[test]
    fn rules_come_back_as_they_were_and_kicads_take_no_room() {
        assert_eq!(value(&ViaRules::default()), Ok(None));
        let mut rules = ViaRules {
            in_pad: ViaInPad::FilledAndCapped,
            stacked_microvias: Some(2),
            ..ViaRules::default()
        };
        let micro = rules.of_mut(ViaKind::Micro);
        micro.aspect_ratio = Some(0.8);
        (micro.cover.filled, micro.cover.capped, micro.cover.tented) = (Some(true), Some(true), [Some(false), None]);
        let written = value(&rules).unwrap().unwrap();
        assert_eq!(read(Some(&written)), rules);
        assert!(written["kinds"].get("through").is_none(), "{written}");
    }

    #[test]
    fn what_cannot_be_is_read_as_kicad_has_it() {
        let file = serde_json::json!({"in_pad": "sometimes", "stacked_microvias": 0,
            "kinds": {"blind": {"aspect_ratio": -1.0}, "through": 7}});
        assert_eq!(read(Some(&file)), ViaRules::default());
        assert_eq!(read(Some(&Value::from(3))), ViaRules::default());
    }
}
