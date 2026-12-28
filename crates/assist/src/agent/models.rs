//! Which models an agent offers. It says so before anything is asked.

use std::path::Path;

use super::{claude, codex, gemini};
use crate::{Kind, home::Home};

/// A model that can be chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// What the program knows it by. `DEFAULT` for the one it takes by itself.
    pub value: String,
    /// "Opus 5.5".
    pub name: String,
    /// How much effort it can take, from the least on: "low" and so on.
    pub efforts: Vec<String>,
}

/// What the first model of each list is known by, which is up to the program.
pub const DEFAULT: &str = "default";

/// What people call a model that a program knows by `id`: "Opus 5.5" for "claude-opus-5-5". One of another make keeps
/// its id.
pub(super) fn name_of(id: &str) -> String {
    let plain = id.split('[').next().unwrap_or(id);
    let (maker, rest) = match (plain.strip_prefix("claude-"), plain.strip_prefix("gpt-")) {
        (Some(rest), _) => ("", rest),
        (_, Some(rest)) => ("GPT-", rest),
        _ => return id.to_owned(),
    };
    let is_number = |part: &str| part.starts_with(|first: char| first.is_ascii_digit());
    // The day that a version is from says nothing to anyone.
    let is_day = |part: &str| part.len() == 8 && part.bytes().all(|byte| byte.is_ascii_digit());
    let mut name = maker.to_owned();
    let mut before = None;
    for part in rest.split('-').filter(|part| !part.is_empty() && !is_day(part)) {
        name += match before {
            None => "",
            Some(before) if is_number(before) && is_number(part) => ".",
            Some(_) => " ",
        };
        let mut letters = part.chars();
        name.extend(letters.next().into_iter().flat_map(char::to_uppercase).chain(letters));
        before = Some(part);
    }
    name
}

/// The models of the account, without the older ones. This waits for the program, which is asked nothing and sent
/// nothing of a design. `home` is the folder for its own login, of a kind that has one.
pub fn models(kind: Kind, program: &Path, home: Option<&Path>) -> Result<Vec<Model>, String> {
    let found = match kind {
        Kind::Claude => claude::models::models(program),
        Kind::Codex => codex::models::models(program),
        Kind::Gemini => gemini::models::models(program, &Home::open(home)?),
    };
    found.ok_or_else(|| "Couldn't find out which models there are.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::name_of;

    #[test]
    fn a_model_goes_by_the_name_people_know() {
        let names = [
            ("claude-opus-5-5", "Opus 5.5"),
            ("claude-opus-5-5[1m]", "Opus 5.5"),
            ("claude-haiku-4-5-20251001", "Haiku 4.5"),
            ("claude-3-5-sonnet-20241022", "3.5 Sonnet"),
            ("gpt-5.5", "GPT-5.5"),
            ("gpt-5.2-codex", "GPT-5.2 Codex"),
            ("qwen3:32b", "qwen3:32b"),
            ("", ""),
        ];
        for (id, name) in names {
            assert_eq!(name_of(id), name);
        }
    }
}
