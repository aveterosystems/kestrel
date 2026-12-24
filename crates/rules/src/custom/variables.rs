//! `${NAME}` in a rule file, which stands for a text variable of the project or for a part of the
//! board's title block.

use ecad_model::{Board, DesignSettings};

/// Fills in the variables that are known. `${Class:name}` is not one: it names a component class.
pub(super) fn expand(source: &str, board: &Board, settings: &DesignSettings) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("${") {
        let Some(length) = rest[start..].find('}') else {
            break;
        };
        let (name, whole) = (&rest[start + 2..start + length], &rest[start..=start + length]);
        out.push_str(&rest[..start]);
        match value(name, board, settings) {
            Some(value) => out.push_str(value),
            None => out.push_str(whole),
        }
        rest = &rest[start + length + 1..];
    }
    out.push_str(rest);
    out
}

fn value<'a>(name: &str, board: &'a Board, settings: &'a DesignSettings) -> Option<&'a str> {
    if let Some(value) = settings.variables.get(name) {
        return Some(value);
    }
    let title = &board.title;
    Some(match name {
        "TITLE" => &title.title,
        "ISSUE_DATE" => &title.date,
        "REVISION" => &title.revision,
        "COMPANY" => &title.company,
        _ => {
            let number: usize = name.strip_prefix("COMMENT")?.parse().ok()?;
            title.comments.get(number.checked_sub(1)?).map_or("", |c| c)
        }
    })
}
