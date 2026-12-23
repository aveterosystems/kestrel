//! The parts that boards and sheets write the same way.

use std::sync::Arc;

use ecad_model::{Arc3, HAlign, LineStyle, Nm, Point, TextStyle, Title, VAlign};

use crate::Node;
use crate::notes::Notes;

/// How far a line that stands in for a curve may be from it.
pub(crate) const CURVE: Nm = 5_000;

pub(crate) fn arc_str(node: Node) -> Arc<str> {
    node.text().into()
}

/// The first value of a list as text, or nothing.
pub(crate) fn first_str(node: Node) -> Arc<str> {
    node.arg(0).map(arc_str).unwrap_or_default()
}

pub(crate) fn first_length(node: Node) -> Option<Nm> {
    node.arg(0)?.length()
}

pub(crate) fn first_number(node: Node) -> Option<f64> {
    node.arg(0)?.number()
}

/// The first two values of a list.
pub(crate) fn pair(node: Node) -> Option<(Nm, Nm)> {
    let mut args = node.args();
    Some((args.next()?.length()?, args.next()?.length()?))
}

pub(crate) fn point(node: Node) -> Option<Point> {
    pair(node).map(|(x, y)| Point::new(x, y))
}

pub(crate) fn arc3(node: Node) -> Option<Arc3> {
    Some(Arc3 {
        start: point(node.get("start")?)?,
        mid: point(node.get("mid")?)?,
        end: point(node.get("end")?)?,
    })
}

/// The corners of a `pts` list. Curved sides become short lines, since outlines hold only points.
pub(crate) fn points<'a>(pts: Node<'a>, notes: &mut Notes<'a>) -> Vec<Point> {
    let mut out = Vec::new();
    for p in pts.args() {
        match p.head() {
            b"xy" => match point(p) {
                Some(p) => out.push(p),
                None => notes.problem("a point without two numbers", p),
            },
            b"arc" => match arc3(p) {
                Some(arc) => {
                    notes.approximate("a curved side of an outline", p);
                    let mut arc = arc.flatten(CURVE);
                    if out.last() == arc.first() {
                        arc.remove(0);
                    }
                    out.extend(arc);
                }
                None => notes.problem("an arc without three points", p),
            },
            _ => notes.unknown(p),
        }
    }
    out
}

#[derive(Clone, Copy)]
pub(crate) struct Stroke {
    pub width: Nm,
    pub style: Option<LineStyle>,
    pub colour: Option<[u8; 4]>,
}

pub(crate) fn stroke<'a>(node: Node<'a>, notes: &mut Notes<'a>) -> Stroke {
    let mut stroke = Stroke {
        width: 0,
        style: None,
        colour: None,
    };
    for c in node.args() {
        match c.head() {
            b"width" => stroke.width = first_length(c).unwrap_or(0),
            b"type" => {
                stroke.style = match c.arg(0).map_or(&b""[..], Node::raw) {
                    b"solid" => Some(LineStyle::Solid),
                    b"dash" => Some(LineStyle::Dash),
                    b"dot" => Some(LineStyle::Dot),
                    b"dash_dot" => Some(LineStyle::DashDot),
                    b"dash_dot_dot" => Some(LineStyle::DashDotDot),
                    _ => None,
                }
            }
            b"color" => stroke.colour = colour(c),
            _ => notes.unknown(c),
        }
    }
    stroke
}

/// Red, green and blue to 255 and opacity to 1. All zero means that no colour was chosen.
pub(crate) fn colour(node: Node) -> Option<[u8; 4]> {
    let mut v = node.args().map(|n| n.number().unwrap_or(0.0));
    let mut next = || v.next().unwrap_or(0.0);
    let rgba = [next() as u8, next() as u8, next() as u8, (next() * 255.0).round() as u8];
    (rgba != [0; 4]).then_some(rgba)
}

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
    for c in node.into_iter().flat_map(Node::args) {
        match c.word() {
            b"font" => {
                for f in c.args() {
                    match f.word() {
                        // Files give the height first.
                        b"size" => style.size = pair(f).map_or(style.size, |(h, w)| (w, h)),
                        b"thickness" => style.thickness = first_length(f).filter(|&t| t > 1),
                        b"bold" => style.bold = f.is_on(),
                        b"italic" => style.italic = f.is_on(),
                        b"face" => style.face = f.arg(0).map(arc_str),
                        b"color" => {
                            if colour(f).is_some() {
                                notes.left_out(f);
                            }
                        }
                        b"line_spacing" => notes.left_out(f),
                        _ => notes.unknown(f),
                    }
                }
            }
            b"justify" => {
                for j in c.args() {
                    match j.word() {
                        b"left" => style.h = HAlign::Left,
                        b"right" => style.h = HAlign::Right,
                        b"top" => style.v = VAlign::Top,
                        b"bottom" => style.v = VAlign::Bottom,
                        b"mirror" => style.mirrored = true,
                        _ => notes.unknown(j),
                    }
                }
            }
            b"hide" => hidden = c.is_on(),
            b"href" => notes.left_out(c),
            _ => notes.unknown(c),
        }
    }
    Effects { style, hidden }
}

pub(crate) fn title<'a>(node: Node<'a>, title: &mut Title, notes: &mut Notes<'a>) {
    for c in node.args() {
        match c.head() {
            b"title" => title.title = first_str(c),
            b"date" => title.date = first_str(c),
            b"rev" => title.revision = first_str(c),
            b"company" => title.company = first_str(c),
            b"comment" => {
                // Nine lines, and an empty one may be missing.
                let n = c.arg(0).and_then(Node::integer).unwrap_or(0);
                if (1..=9).contains(&n) {
                    let n = n as usize;
                    title.comments.resize(title.comments.len().max(n), "".into());
                    title.comments[n - 1] = c.arg(1).map(arc_str).unwrap_or_default();
                }
            }
            _ => notes.unknown(c),
        }
    }
}

/// `A4`, `A4 portrait` or `User 200 100`.
pub(crate) fn paper(node: Node) -> Arc<str> {
    let words: Vec<_> = node.args().map(Node::text).collect();
    words.join(" ").into()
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
