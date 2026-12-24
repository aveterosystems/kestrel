//! Filling in `${...}` in the texts of a board.
//!
//! The names are those of FOOTPRINT::ResolveTextVar in KiCad's pcbnew/footprint.cpp and
//! BOARD::ResolveTextVar in pcbnew/board.cpp, read as by ExpandTextVars in common/common.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::cell::Cell;

use ecad_model::{Board, Footprint, LayerId, Pad};

use crate::escapes::unescape;

/// How much variables may add to one text, so names that keep filling in more names end.
const MOST: usize = 1 << 16;

/// How deep a variable can hold another.
const DEEPEST: u32 = 6;

/// Stands for the `${` of a name that was written as `\${` to be left alone, until all are filled in.
const LEFT_ALONE: &str = "\u{FDD0}";

/// What a text says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filled {
    pub text: String,
    /// The first variable that nobody knows, such as `${NOBODY}`. It stays in the text as written.
    pub unknown: Option<String>,
}

/// The text with its variables filled in and its escapes undone, for a text of this part, if any.
// shortcut: expressions in @{} and the project's own variables stay as written, fill them in once the model carries those
pub fn fill_in(text: &str, layer: LayerId, part: Option<&Footprint>, board: &Board) -> Filled {
    let filler = Filler {
        layer,
        board,
        left: Cell::new(MOST),
    };
    let text = filler.fill(unescape(text), part, 0);
    let unknown = text.find("${").and_then(|start| {
        let rest = &text[start..];
        Some(rest[..=closing(rest)?].to_owned())
    });
    let text = text.replace(LEFT_ALONE, "${");
    Filled { text, unknown }
}

struct Filler<'a> {
    layer: LayerId,
    board: &'a Board,
    left: Cell<usize>,
}

impl Filler<'_> {
    /// `depth` is how many variables this text came out of.
    fn fill(&self, mut text: String, part: Option<&Footprint>, depth: u32) -> String {
        for _ in 0..DEEPEST {
            if !text.contains("${") {
                break;
            }
            let next = self.once(&text, part, depth);
            if next == text {
                break;
            }
            text = next;
        }
        text
    }

    fn once(&self, text: &str, part: Option<&Footprint>, depth: u32) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("${") {
            if let Some(before) = rest[..start].strip_suffix('\\') {
                out.extend([before, LEFT_ALONE]);
                rest = &rest[start + 2..];
                continue;
            }
            out.push_str(&rest[..start]);
            rest = &rest[start..];
            let Some(end) = closing(rest) else {
                break;
            };
            let mut name = rest[2..end].to_owned();
            if name.contains("${") && depth < DEEPEST {
                name = self.once(&name, part, depth + 1);
            }
            match self.value(&name, part, depth) {
                Some(value) => out.push_str(&value),
                None => out.extend(["${", &name, "}"]),
            }
            rest = &rest[end + 1..];
        }
        out + rest
    }

    fn value(&self, name: &str, part: Option<&Footprint>, depth: u32) -> Option<String> {
        self.spend(1)?;
        // Notes to the rule checks are not drawn, nor is a variable without a name.
        let notes = ["DRC_WARNING", "DRC_ERROR", "ERC_WARNING", "ERC_ERROR"];
        if name.is_empty() || notes.iter().any(|note| name.starts_with(note)) {
            return Some(String::new());
        }
        if name == "LAYER" {
            let layer = self.board.layers.get(self.layer.0 as usize)?;
            return Some(layer.title.as_ref().unwrap_or(&layer.name).to_string());
        }
        if let Some(field) = part.and_then(|p| field(name, p)) {
            self.spend(field.len())?;
            // What it says is about its own part, whoever asks.
            return (depth < DEEPEST).then(|| self.fill(unescape(field), part, depth + 1));
        }
        if let Some(found) = part.and_then(|p| of_part(name, p, self.board)) {
            return self.spend(found.len()).map(|()| found.to_owned());
        }
        if let Some((reference, rest)) = name.split_once(':') {
            let other = self
                .board
                .footprints
                .iter()
                .find(|f| f.reference().eq_ignore_ascii_case(reference) || *f.uuid == *reference)?;
            return self.value(rest, Some(other), depth);
        }
        let found = of_board(name, self.board)?;
        self.spend(found.len()).map(|()| found.to_owned())
    }

    fn spend(&self, much: usize) -> Option<()> {
        self.left.set(self.left.get().checked_sub(much)?);
        Some(())
    }
}

/// Where the brace that a variable opens is closed.
fn closing(variable: &str) -> Option<usize> {
    let mut depth = 0;
    variable.bytes().position(|byte| {
        depth += i32::from(byte == b'{') - i32::from(byte == b'}');
        byte == b'}' && depth == 0
    })
}

/// A text that belongs to a part.
fn field<'a>(name: &str, part: &'a Footprint) -> Option<&'a str> {
    match name {
        "REFERENCE" => Some(part.reference()),
        "VALUE" => Some(part.value()),
        _ => part.property(name),
    }
}

/// What else is known of a part. KiCad shows this as the file has it, so escapes stay.
fn of_part<'a>(name: &str, part: &'a Footprint, board: &'a Board) -> Option<&'a str> {
    let (library, short) = part.library.split_once(':').unwrap_or(("", &part.library));
    let pad = |rest: &str| part.pads.iter().find(|p| Some(&*p.number) == rest.strip_suffix(')'));
    let net = |p: &Pad| board.nets.get(p.net.0 as usize).map_or("", |n| &n.name);
    match name.split_once('(') {
        Some(("NET_NAME", n)) => pad(n).map(net),
        Some(("SHORT_NET_NAME", n)) => net(pad(n)?).rsplit('/').next(),
        Some(("PIN_NAME", n)) => Some(pad(n)?.function.as_deref().unwrap_or("")),
        _ => match name {
            "FOOTPRINT_LIBRARY" => Some(library),
            "FOOTPRINT_NAME" => Some(short),
            _ => None,
        },
    }
}

fn of_board<'a>(name: &str, board: &'a Board) -> Option<&'a str> {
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
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(text: &str, board: &Board) -> Filled {
        fill_in(text, LayerId(0), None, board)
    }

    #[test]
    fn names_nobody_knows_are_told() {
        let mut board = Board::default();
        board.title.revision = "B".into();
        let told = says("rev ${REVISION}, ${NOBODY}${DRC_ERROR check me} ${open", &board);
        assert_eq!(told.text, "rev B, ${NOBODY} ${open");
        assert_eq!(told.unknown.as_deref(), Some("${NOBODY}"));
        // This one is meant to be drawn.
        let meant = says("\\${NOBODY} ${open", &board);
        assert_eq!(meant.text, "${NOBODY} ${open");
        assert_eq!(meant.unknown, None);
    }

    #[test]
    fn a_circle_of_names_ends() {
        let mut board = Board::default();
        board.title.title = "${COMPANY}${COMPANY}".into();
        board.title.company = "${TITLE}${TITLE}".into();
        assert!(says("${TITLE}", &board).text.len() < 4 * MOST);
        let nested = "${".repeat(10_000) + &"}".repeat(10_000);
        says(&nested, &board);
        says(&"${".repeat(100_000), &board);
    }
}
