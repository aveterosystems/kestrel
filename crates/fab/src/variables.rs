//! Filling in `${...}` in texts, telling names that nobody knows, and undoing escapes.
//!
//! The names are those of FOOTPRINT::ResolveTextVar in KiCad's pcbnew/footprint.cpp and
//! BOARD::ResolveTextVar in pcbnew/board.cpp. Escapes are those of UnescapeString in
//! common/string_utils.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{Board, Footprint, LayerId, Pad};

/// The longest a text may grow, so names that keep filling in more names end.
const LONGEST: usize = 1 << 16;

/// Characters that a file may hold as a word in braces.
const ESCAPES: [(&str, &str); 14] = [
    ("dblquote", "\""),
    ("quote", "'"),
    ("lt", "<"),
    ("gt", ">"),
    ("backslash", "\\"),
    ("slash", "/"),
    ("bar", "|"),
    ("comma", ","),
    ("colon", ":"),
    ("space", " "),
    ("dollar", "$"),
    ("tab", "\t"),
    ("return", "\n"),
    ("brace", "{"),
];

/// The text as it is shown, without `{slash}` and the like.
pub(crate) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open + 1..];
        let word = |(name, _): &&(&str, &str)| rest.strip_prefix(name).is_some_and(|r| r.starts_with('}'));
        // After these a brace belongs to a variable or to markup.
        let known = ESCAPES
            .iter()
            .find(word)
            .filter(|_| !out.ends_with(['$', '~', '^', '_']));
        if let Some((name, character)) = known {
            out.push_str(character);
            rest = &rest[name.len() + 1..];
        } else {
            out.push('{');
        }
    }
    out + rest
}

/// The text with its variables filled in and its escapes undone. Names nobody knows stay as written.
pub(crate) fn fill_in(text: &str, layer: LayerId, part: Option<&Footprint>, board: &Board) -> String {
    let mut out = unescape(text);
    // One variable can hold another, but a circle of them has to end.
    for _ in 0..8 {
        let next = once(&out, |name| value(name, layer, part, board));
        if next == out {
            break;
        }
        out = next;
    }
    out
}

/// The first variable still in a text, such as `${NOBODY}`.
pub(crate) fn unknown(text: &str) -> Option<&str> {
    let rest = &text[text.find("${")?..];
    Some(&rest[..=rest.find('}')?])
}

fn once(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('}').filter(|_| out.len() < LONGEST) else {
            break;
        };
        match value(&rest[2..end]) {
            Some(v) => out.push_str(&unescape(&v)),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

fn value(name: &str, layer: LayerId, part: Option<&Footprint>, board: &Board) -> Option<String> {
    // Notes to the rule checks are not drawn.
    if ["DRC_WARNING", "DRC_ERROR", "ERC_WARNING", "ERC_ERROR"]
        .iter()
        .any(|n| name.starts_with(n))
    {
        return Some(String::new());
    }
    if name == "LAYER" {
        let l = board.layers.get(layer.0 as usize)?;
        return Some(l.title.as_ref().unwrap_or(&l.name).to_string());
    }
    if let Some(found) = part.and_then(|p| of_part(name, p, board)) {
        return Some(found);
    }
    if let Some((reference, rest)) = name.split_once(':') {
        let other = board
            .footprints
            .iter()
            .find(|f| f.reference().eq_ignore_ascii_case(reference) || *f.uuid == *reference)?;
        return value(rest, layer, Some(other), board);
    }
    of_board(name, board)
}

fn of_part(name: &str, part: &Footprint, board: &Board) -> Option<String> {
    let (library, short) = part.library.split_once(':').unwrap_or(("", &part.library));
    let pad = |rest: &str| part.pads.iter().find(|p| Some(&*p.number) == rest.strip_suffix(')'));
    let net = |p: &Pad| board.nets.get(p.net.0 as usize).map_or("", |n| &n.name);
    let found = match name.split_once('(') {
        Some(("NET_NAME", n)) => net(pad(n)?),
        Some(("SHORT_NET_NAME", n)) => net(pad(n)?).rsplit('/').next()?,
        Some(("PIN_NAME", n)) => pad(n)?.function.as_deref().unwrap_or(""),
        _ => match name {
            "REFERENCE" => part.reference(),
            "VALUE" => part.value(),
            "FOOTPRINT_LIBRARY" => library,
            "FOOTPRINT_NAME" => short,
            _ => {
                &part
                    .properties
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name))?
                    .value
            }
        },
    };
    Some(found.to_owned())
}

fn of_board(name: &str, board: &Board) -> Option<String> {
    let title = &board.title;
    let found = match name {
        "TITLE" => &title.title,
        "ISSUE_DATE" => &title.date,
        "REVISION" => &title.revision,
        "COMPANY" => &title.company,
        "PAPER" => &title.paper,
        _ => {
            let number: usize = name.strip_prefix("COMMENT")?.parse().ok()?;
            title.comments.get(number.checked_sub(1)?)?
        }
    };
    Some(found.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_names_are_filled_in_and_others_are_told() {
        let mut board = Board::default();
        board.title.revision = "B".into();
        let out = fill_in(
            "rev ${REVISION}, ${NOBODY}${DRC_ERROR check me} ${open",
            LayerId(0),
            None,
            &board,
        );
        assert_eq!(out, "rev B, ${NOBODY} ${open");
        assert_eq!(unknown(&out), Some("${NOBODY}"));
        assert_eq!(unknown("rev B ${open"), None);
    }

    #[test]
    fn escapes_are_undone_but_not_in_markup() {
        for (text, shown) in [
            ("{dblquote}A{slash}B{dblquote}", "\"A/B\""),
            ("~{slash} ${lt}", "~{slash} ${lt}"),
            ("{A{comma}{B", "{A,{B"),
        ] {
            assert_eq!(unescape(text), shown);
        }
    }

    #[test]
    fn a_circle_of_names_ends() {
        let mut board = Board::default();
        board.title.title = "${COMPANY}${COMPANY}".into();
        board.title.company = "${TITLE}${TITLE}".into();
        assert!(fill_in("${TITLE}", LayerId(0), None, &board).len() < 4 * LONGEST);
    }
}
