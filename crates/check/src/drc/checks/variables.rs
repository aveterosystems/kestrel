//! Texts with a variable that nothing gives a value, and findings that are written on the board.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_misc.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::Footprint;
use ecad_rules::Item;

use super::{Check, Finding, Kind, Scene, item_of, items, never_near, position};

pub(super) const VARIABLES: Check = Check {
    kinds: &[Kind::UnresolvedVariable, Kind::Warning, Kind::Error],
    subjects: |scene| {
        items(
            scene,
            |_, item| matches!(item, Item::Text(text, _) if text.text.contains("${")),
        )
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item @ Item::Text(text, footprint))) = item_of(scene, subject) else {
            return;
        };
        let before = out.len();
        for (escaped, name) in names(&text.text) {
            let written = [("DRC_ERROR", Kind::Error), ("DRC_WARNING", Kind::Warning)];
            let told = written
                .into_iter()
                .find_map(|(word, kind)| Some((kind, name.strip_prefix(word)?)));
            if let Some((kind, words)) = told.filter(|_| !escaped) {
                out.push(Finding::new(kind, [id], position(item)).noting(words.trim()));
            }
        }
        let unknown = names(&text.text).find(|(_, name)| !is_known(scene, footprint, name, 0));
        if let Some((_, name)) = unknown.filter(|_| out.len() == before) {
            out.push(Finding::new(Kind::UnresolvedVariable, [id], position(item)).noting(name));
        }
    },
};

/// The names in `${...}`, and whether a backslash is before each.
fn names(text: &str) -> impl Iterator<Item = (bool, &str)> {
    text.match_indices("${").filter_map(|(at, _)| {
        let rest = &text[at + 2..];
        Some((text[..at].ends_with('\\'), &rest[..rest.find('}')?]))
    })
}

const OF_THE_BOARD: [&str; 13] = [
    "LAYER",
    "FILENAME",
    "FILEPATH",
    "TITLE",
    "REVISION",
    "COMPANY",
    "ISSUE_DATE",
    "CURRENT_DATE",
    "PROJECTNAME",
    "PAPER",
    "VARIANT",
    "VARIANT_DESC",
    "KICAD_VERSION",
];
const OF_A_FOOTPRINT: [&str; 4] = ["REFERENCE", "VALUE", "FOOTPRINT_LIBRARY", "FOOTPRINT_NAME"];
/// Those that name a pad.
const OF_A_PAD: [&str; 4] = ["NET_NAME(", "SHORT_NET_NAME(", "NET_CLASS(", "PIN_NAME("];

/// A value can have more variables in it, but a circle of them has to end.
fn is_known(scene: &Scene, footprint: Option<&Footprint>, name: &str, depth: usize) -> bool {
    let settled = |value: &str| depth < 8 && names(value).all(|(_, name)| is_known(scene, footprint, name, depth + 1));
    let property = footprint.and_then(|f| {
        let mut all = f.properties.iter();
        all.find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| &p.value)
    });
    if let Some(value) = property.or(scene.rules.settings().variables.get(name)) {
        return settled(value);
    }
    let is_comment = name.strip_prefix("COMMENT").is_some_and(|n| n.parse::<u8>().is_ok());
    let is_of_a_pad = OF_A_PAD.iter().any(|start| name.starts_with(start));
    let is_of_the_part = footprint.is_some() && (is_of_a_pad || OF_A_FOOTPRINT.contains(&name));
    // What names another footprint says so in the text itself when there is none.
    OF_THE_BOARD.contains(&name) || is_comment || is_of_the_part || name.contains(':')
}
