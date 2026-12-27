//! Lengths, counts and lists in what is said.

use ecad_model::{Nm, to_mm};

/// Such as "0.25 mm".
pub fn mm(length: Nm) -> String {
    format!("{} mm", trimmed(to_mm(length), 3))
}

/// Without noughts at the end, which say nothing.
pub fn trimmed(figure: f64, digits: usize) -> String {
    let text = format!("{figure:.digits$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

/// "1 via" or "3 vias".
pub fn counted(count: usize, one: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    }
}

/// The first of them with commas between, and how many more there are.
pub fn listed<T: AsRef<str>>(all: impl IntoIterator<Item = T>, most: usize) -> String {
    let all: Vec<T> = all.into_iter().collect();
    let shown: Vec<&str> = all.iter().take(most).map(AsRef::as_ref).collect();
    let shown = shown.join(", ");
    match all.len().saturating_sub(most) {
        0 if all.is_empty() => "none".to_owned(),
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}
