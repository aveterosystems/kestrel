//! How a text is drawn, and how its overbars are written.

use ecad_model::{HAlign, Nm, TextStyle, VAlign};

use super::{colour, first_length, pair, shared_text};
use crate::Node;
use crate::notes::Notes;

pub(crate) struct Effects {
    pub style: TextStyle,
    pub hidden: bool,
}

/// How a text is drawn. `size` is for text whose file does not say.
pub(crate) fn effects<'a>(node: Option<Node<'a>>, size: Nm, notes: &mut Notes<'a>) -> Effects {
    let mut style = TextStyle {
        size: (size, size),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Centre,
        v: VAlign::Middle,
        face: None,
    };
    let mut hidden = false;
    for word in node.into_iter().flat_map(Node::args) {
        match word.word() {
            b"font" => font(word, &mut style, notes),
            b"justify" => justify(word, &mut style, notes),
            b"hide" => hidden = word.is_on(),
            b"href" => notes.left_out(word),
            _ => notes.unknown(word),
        }
    }
    Effects { style, hidden }
}

fn font<'a>(node: Node<'a>, style: &mut TextStyle, notes: &mut Notes<'a>) {
    for word in node.args() {
        match word.word() {
            // Files give the height first.
            b"size" => style.size = pair(word).map_or(style.size, |(height, width)| (width, height)),
            b"thickness" => style.thickness = first_length(word).filter(|&thickness| thickness > 1),
            b"bold" => style.bold = word.is_on(),
            b"italic" => style.italic = word.is_on(),
            b"face" => style.face = word.arg(0).map(shared_text),
            b"color" => {
                if colour(word).is_some() {
                    notes.left_out(word);
                }
            }
            b"line_spacing" => notes.left_out(word),
            _ => notes.unknown(word),
        }
    }
}

fn justify<'a>(node: Node<'a>, style: &mut TextStyle, notes: &mut Notes<'a>) {
    for word in node.args() {
        match word.word() {
            b"left" => style.h = HAlign::Left,
            b"right" => style.h = HAlign::Right,
            b"top" => style.v = VAlign::Top,
            b"bottom" => style.v = VAlign::Bottom,
            b"mirror" => style.mirrored = true,
            _ => notes.unknown(word),
        }
    }
}

/// Overbars before KiCad 6 were `~NAME~`, and are `~{NAME}` since.
///
/// Ported from KiCad's `common/string_utils.cpp`. Copyright The KiCad Developers, see AUTHORS.txt
/// for contributors. GPL-3.0-or-later.
pub(crate) fn new_overbars(old: &str) -> String {
    let mut out = String::with_capacity(old.len() + 2);
    let mut open = false;
    let mut chars = old.chars().peekable();
    if old == "~" {
        return old.to_owned();
    }
    while let Some(c) = chars.next() {
        if c != '~' {
            // A space ended an overbar too.
            if open && matches!(c, ' ' | '}' | ')') {
                out.push('}');
                open = false;
            }
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('~') => {
                chars.next();
                if chars.peek() == Some(&'{') {
                    return old.to_owned();
                }
                out.push('~');
            }
            // This is the new form already.
            Some('{') => return old.to_owned(),
            _ => {
                out.push_str(if open { "}" } else { "~{" });
                open = !open;
            }
        }
    }
    if open {
        out.push('}');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_overbars_become_new_ones() {
        for (old, new) in [
            ("~CS", "~{CS}"),
            ("~RD~/WR", "~{RD}/WR"),
            ("~A B", "~{A} B"),
            ("a~~b", "a~b"),
            ("~{X}", "~{X}"),
            ("~", "~"),
        ] {
            assert_eq!(new_overbars(old), new);
        }
    }
}
