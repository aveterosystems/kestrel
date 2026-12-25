//! Breaking a text into lines that fit a box.
//!
//! Ported from FONT::LinebreakText and wordbreakMarkup in KiCad's common/font/font.cpp.
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{Nm, TextStyle};

use crate::layout::lines;
use crate::line::{kicad, measure, measure_nodes};
use crate::markup::{self, Node};

/// Breaks lines longer than `room` between their words. A word on its own is never broken.
///
/// KiCad's room is the box less its margins and the pen.
pub fn wrap(text: &str, style: &TextStyle, room: Nm) -> String {
    let broken: Vec<String> = lines(text).map(|line| wrap_line(line, style, room)).collect();
    broken.join("\n")
}

fn wrap_line(line: &str, style: &TextStyle, room: Nm) -> String {
    let space = measure(" ", style, &kicad);
    let mut out = String::new();
    // Spaces are only written once a word follows them on the same line.
    let (mut length, mut spaces, mut broken) = (0, 0, false);
    for (word, width) in words(line, style) {
        if spaces > 0 && length + spaces * space + width > room {
            out.push('\n');
            (length, spaces, broken) = (0, 0, true);
        }
        if word == " " {
            spaces += 1;
            continue;
        }
        if !broken {
            out.extend((0..spaces).map(|_| ' '));
            length += spaces * space;
        }
        broken = false;
        let bare = word.strip_suffix(' ');
        out.push_str(bare.unwrap_or(&word));
        spaces = i64::from(bare.is_some());
        length += width;
    }
    out
}

/// The words of a line, each with the space after it but measured without. Markup is never broken,
/// and belongs to the word it touches.
fn words(line: &str, style: &TextStyle) -> Vec<(String, Nm)> {
    let mut out: Vec<(String, Nm)> = vec![];
    let mut add = |piece: &str, width| match out.last_mut().filter(|(word, _)| !word.ends_with(' ')) {
        Some(last) => {
            last.0.push_str(piece);
            last.1 += width;
        }
        None => out.push((piece.to_owned(), width)),
    };
    for node in markup::parse(line) {
        match &node {
            Node::Plain(text) => {
                for word in text.split_inclusive(' ') {
                    let bare = word.trim_end();
                    let shown = if bare.is_empty() { word } else { bare };
                    add(word, measure_nodes(&[Node::Plain(shown)], style, &kicad));
                }
            }
            Node::Mark(..) => {
                let mut source = String::new();
                node.write(&mut source);
                add(&source, measure_nodes(&[node], style, &kicad));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{pen, tests::style};
    use ecad_model::MM;

    /// What KiCad 10.0.0 draws in a text box 15 mm wide, with margins of 0.75 mm.
    #[test]
    fn lines_break_where_kicad_breaks_them() {
        let room = 15 * MM - 2 * 750_000 - pen(&style());
        for (text, lines) in [
            (
                "one two three four five six seven eight nine ten",
                "one two three\nfour five six\nseven eight nine\nten",
            ),
            ("aa  bb   cc    dd     ee      ff", "aa  bb   cc\ndd     ee      ff"),
            (
                "~{RST one two}_{sub} three ~{four five six} seven",
                "~{RST one two}_{sub}\nthree\n~{four five six}\nseven",
            ),
            ("  lead in words here and there", "  lead in words\nhere and there"),
            (
                "averyveryverylongwordindeed ok go",
                "averyveryverylongwordindeed\nok go",
            ),
            ("x\ty\tz tab words here", "x\ty\tz tab\nwords here"),
            ("tail words come here \n\n", "tail words come\nhere\n"),
            // Spaces can start a line that stays empty, which does not count at the end of a text.
            ("ends with spaces      ", "ends with spaces\n"),
        ] {
            assert_eq!(wrap(text, &style(), room), lines);
        }
    }

    /// The cases of OverbarMultipleSpacesWidth in KiCad's qa/tests/common/test_markup_parser.cpp.
    #[test]
    fn spaces_in_markup_stay() {
        for text in [
            "~{     }",
            "A ~{     }",
            "A ~{  B  }",
            "~{     } end",
            "/~{     }",
            "_{     }",
        ] {
            assert_eq!(wrap(text, &style(), 100 * MM), text);
        }
    }
}
