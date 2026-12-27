//! Words as they are compared, and the names that makers have for the same thing.

/// Chapters that every datasheet has, under the names that different makers give them.
const SAME: &[&[&str]] = &[
    &[
        "absolute maximum ratings",
        "maximum ratings",
        "absolute maximum",
        "limiting values",
    ],
    &[
        "recommended layout",
        "layout example",
        "layout guidelines",
        "layout recommendations",
        "layout considerations",
        "board layout",
        "layout guide",
        "layout guidance",
        "layout information",
    ],
    &[
        "land pattern",
        "footprint",
        "solder pad",
        "soldering footprint",
        "mounting pad",
        "suggested pad layout",
        "recommended pads",
    ],
    &[
        "pin table",
        "pin functions",
        "pin description",
        "pin configuration",
        "pin definition",
        "pin assignment",
        "pinout",
        "terminal functions",
    ],
    &[
        "typical application",
        "application circuit",
        "typical operating circuit",
        "application schematic",
        "simplified schematic",
        "reference circuit",
    ],
    &["input capacitor", "input capacitance", "cin"],
    &["output capacitor", "output capacitance", "cout"],
    &["bootstrap capacitor", "boot capacitor", "bst capacitor"],
    &["thermal resistance", "thermal characteristics", "thermal information"],
    &["power dissipation", "power consumption"],
    &[
        "recommended operating conditions",
        "operating conditions",
        "operating ratings",
    ],
];

/// The words of a text, as they are compared: in small letters and without their endings, so that `Recommendations`
/// is the same as `recommended`.
pub(super) fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase().replace('_', "");
    let parts = lower.split(|c: char| !c.is_alphanumeric());
    parts.filter(|part| !part.is_empty()).map(stem).collect()
}

fn stem(word: &str) -> String {
    let endings = ["ations", "ation", "ings", "ing", "ed", "es", "s", "e"];
    let is_plain = word.bytes().all(|b| b.is_ascii_lowercase());
    let stem = endings
        .iter()
        .filter(|_| is_plain)
        .find_map(|end| word.strip_suffix(end).filter(|stem| stem.len() > 2));
    stem.unwrap_or(word).to_owned()
}

/// What is asked for, and the other names of it if it is something that every datasheet has.
pub(super) fn names(asked: &str) -> Vec<Vec<String>> {
    let asked = words(asked);
    let is_in = |name: &&str| holds(&asked, &words(name));
    let group = SAME.iter().find(|group| group.iter().any(&is_in));
    let mut names = vec![asked.clone()];
    names.extend(group.into_iter().copied().flatten().map(|name| words(name)));
    let mut seen = Vec::new();
    names.retain(|name| {
        !name.is_empty() && !seen.contains(name) && {
            seen.push(name.clone());
            true
        }
    });
    names
}

/// Whether the words are there, next to each other.
pub(super) fn holds(text: &[String], name: &[String]) -> bool {
    !name.is_empty() && text.windows(name.len()).any(|part| part == name)
}
