//! KiCad's stroke font.
//!
//! Ported from KiCad's common/font/stroke_font.cpp, common/font/font.cpp, common/font/glyph.cpp,
//! include/font/font_metrics.h, include/markup_parser.h, common/gr_text.cpp,
//! EDA_TEXT::GetEffectiveTextPenWidth in common/eda_text.cpp, and the variables in
//! pcbnew/footprint.cpp and pcbnew/board.cpp.
//! Copyright (C) 2012 Torsten Hueter, torstenhtr <at> gmx.de
//! Copyright (C) 2013 CERN
//! Copyright (C) 2021 Ola Rinta-Koski
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::sync::{LazyLock, OnceLock};

use ecad_model::*;

static FONT: &str = include_str!("newstroke.txt");

/// A letter whose size is 1, with its baseline at y = 0 and y pointing down.
#[derive(Debug, Default)]
pub struct Glyph {
    pub width: f64,
    pub strokes: Vec<Vec<[f64; 2]>>,
}

static LINES: LazyLock<Vec<(&str, OnceLock<Glyph>)>> = LazyLock::new(|| {
    let data = FONT.split_once("\n\n").map_or("", |(_, d)| d);
    data.lines().map(|l| (l, OnceLock::new())).collect()
});

/// Where the glyph of a character sits in the font. Unknown ones become a question mark.
pub fn glyph_index(c: char) -> usize {
    let i = (c as usize).wrapping_sub(' ' as usize);
    if i < LINES.len() {
        i
    } else {
        '?' as usize - ' ' as usize
    }
}

pub fn glyph(index: usize) -> &'static Glyph {
    static NONE: Glyph = Glyph {
        width: 0.0,
        strokes: vec![],
    };
    let Some((line, cell)) = LINES.get(index) else {
        return &NONE;
    };
    cell.get_or_init(|| {
        let value = |b: u8| b as f64 - b'R' as f64;
        let mut pairs = line.as_bytes().as_chunks::<2>().0.iter();
        let Some(first) = pairs.next() else {
            return Glyph::default();
        };
        let start = value(first[0]) / 21.0;
        let mut strokes = vec![vec![]];
        for p in pairs {
            if p == b" R" {
                strokes.push(vec![]);
            } else if let Some(s) = strokes.last_mut() {
                s.push([value(p[0]) / 21.0 - start, (value(p[1]) - 8.0) / 21.0]);
            }
        }
        strokes.retain(|s| !s.is_empty());
        Glyph {
            width: value(first[1]) / 21.0 - start,
            strokes,
        }
    })
}

/// Text split at its markup: `~{...}` is a bar over, `^{...}` raised and `_{...}` lowered.
#[derive(Debug, PartialEq)]
enum Node<'a> {
    Plain(&'a str),
    Mark(char, Vec<Node<'a>>),
}

/// Reads up to the closing brace when `depth` is above zero, and gives back what follows it.
fn markup(mut s: &str, depth: u32) -> Option<(Vec<Node<'_>>, &str)> {
    let mut out = vec![];
    let mut i = 0;
    while let Some(&byte) = s.as_bytes().get(i) {
        if depth > 0 && byte == b'}' {
            out.push(Node::Plain(&s[..i]));
            return Some((out, &s[i + 1..]));
        }
        let open = s.as_bytes().get(i + 1) == Some(&b'{');
        if open && matches!(byte, b'~' | b'^' | b'_') && depth < 16 {
            match markup(&s[i + 2..], depth + 1) {
                Some((kids, rest)) => {
                    out.push(Node::Plain(&s[..i]));
                    out.push(Node::Mark(byte as char, kids));
                    (s, i) = (rest, 0);
                    continue;
                }
                // No closing brace is left for this one either.
                None if depth > 0 => return None,
                None => {}
            }
        }
        // `{slash}` and the like stand for one character inside braces.
        if depth > 0
            && byte == b'{'
            && let Some(end) = s[i..].find('}')
        {
            i += end;
        }
        i += 1;
    }
    out.push(Node::Plain(s));
    (depth == 0).then_some((out, ""))
}

#[cfg(test)]
fn plain(s: &str) -> String {
    fn walk(nodes: &[Node], out: &mut String) {
        for n in nodes {
            match n {
                Node::Plain(s) => out.push_str(s),
                Node::Mark(_, kids) => walk(kids, out),
            }
        }
    }
    let mut out = String::new();
    walk(&markup(s, 0).map(|m| m.0).unwrap_or_default(), &mut out);
    out
}

/// How wide a pen draws this text.
pub fn pen(style: &TextStyle) -> Nm {
    let (w, h) = (style.size.0.abs(), style.size.1.abs());
    let usual = w as f64 / if style.bold { 5.0 } else { 8.0 };
    let pen = style.thickness.filter(|&t| t > 1).unwrap_or(usual.round() as Nm);
    pen.min((w.min(h) as f64 * 0.25).round() as Nm)
}

struct Pen<'a> {
    style: &'a TextStyle,
    out: Option<&'a mut Vec<Vec<[f64; 2]>>>,
}

impl Pen<'_> {
    /// Writes one run and gives the place after it. `script` is ' ', '^' or '_'.
    fn run(&mut self, text: &str, start: [i64; 2], script: char) -> [i64; 2] {
        let mut cursor = start;
        let mut size = [self.style.size.0 as f64, self.style.size.1 as f64];
        if script != ' ' {
            size = size.map(|v| v * 0.8);
            cursor[1] += (size[1] * if script == '_' { 0.15 } else { -0.35 }) as i64;
        }
        let space = glyph(0).width;
        let full = self.style.size.0 as f64;
        let mut count = 0;
        for c in text.chars() {
            match c {
                '\t' => {
                    count = (count / 4 + 1) * 4 - 1;
                    let mut x = start[0] + (full * count as f64 + full * space) as i64;
                    while x <= cursor[0] && full >= 1.0 {
                        count += 4;
                        x += (full * 4.0) as i64;
                    }
                    cursor[0] = x;
                }
                ' ' => cursor[0] += (size[0] * space).round() as i64,
                _ => {
                    let g = glyph(glyph_index(c));
                    if let Some(out) = &mut self.out {
                        let tilt = if self.style.italic { 0.125 } else { 0.0 };
                        out.extend(g.strokes.iter().map(|s| {
                            s.iter()
                                .map(|&[x, y]| {
                                    let y = y * size[1];
                                    [x * size[0] - y * tilt + cursor[0] as f64, y + cursor[1] as f64]
                                })
                                .collect()
                        }));
                    }
                    cursor[0] += (g.width * size[0]).round() as i64;
                }
            }
            count += 1;
        }
        [cursor[0], start[1]]
    }

    fn nodes(&mut self, nodes: &[Node], mut at: [i64; 2], script: char) -> [i64; 2] {
        for n in nodes {
            match n {
                Node::Plain(s) => at = self.run(s, at, script),
                Node::Mark('~', kids) => {
                    let end = self.nodes(kids, at, script);
                    if let Some(out) = &mut self.out {
                        let (trim, up) = (self.style.size.0 as f64 * 0.1, self.style.size.1 as f64 * 1.23);
                        out.push(vec![
                            [at[0] as f64 + trim, at[1] as f64 - up],
                            [end[0] as f64 - trim, end[1] as f64 - up],
                        ]);
                    }
                    at = end;
                }
                Node::Mark(c, kids) => at = self.nodes(kids, at, *c),
            }
        }
        at
    }
}

/// How wide the widest line is, without the gap after its last letter.
///
/// Ported from FONT::StringBoundaryLimits, before it adds room for the pen.
pub fn width(text: &str, style: &TextStyle) -> f64 {
    let line = |l: &str| {
        let nodes = markup(l, 0).map(|m| m.0).unwrap_or_default();
        Pen { style, out: None }.nodes(&nodes, [0, 0], ' ')[0]
    };
    text.split('\n').map(line).max().unwrap_or(0) as f64 - 0.2 * style.size.0 as f64
}

/// The strokes of a text around its own anchor, before it is mirrored or turned.
pub fn strokes(text: &str, style: &TextStyle) -> Vec<Vec<[f64; 2]>> {
    let mut out = vec![];
    // As in KiCad, an empty line at the very end does not count.
    let lines: Vec<&str> = text.strip_suffix('\n').unwrap_or(text).split('\n').collect();
    let height = style.size.1 as f64;
    let pitch = (height * 1.68 * 0.9583) as i64;
    let tall = (height * 1.17) as i64 + pitch * (lines.len() as i64 - 1);
    let pen = pen(style) as f64;
    let dx = (pen / 1.52) as i64;
    let mut y = (style.size.1 as f64 - pen * 0.052) as i64;
    match style.v {
        VAlign::Top => {}
        VAlign::Middle => y -= tall / 2,
        VAlign::Bottom => y -= tall,
    }
    for line in lines {
        let nodes = markup(line, 0).map(|m| m.0).unwrap_or_default();
        let width = Pen { style, out: None }.nodes(&nodes, [0, 0], ' ')[0];
        let x = match style.h {
            HAlign::Left => dx,
            HAlign::Centre => -width / 2,
            HAlign::Right => -(width + dx),
        };
        Pen {
            style,
            out: Some(&mut out),
        }
        .nodes(&nodes, [x, y], ' ');
        y += pitch;
    }
    out
}

/// From a text's own frame to the board.
pub fn place(t: &Text, [x, y]: [f64; 2]) -> Point {
    let x = if t.style.mirrored { -x } else { x };
    Point::new(x.round() as Nm, y.round() as Nm).rotated(t.angle) + t.at
}

/// Fills in `${...}`. Names nobody knows stay as written.
pub fn resolve(text: &str, layer: LayerId, part: Option<&Footprint>, board: &Board) -> String {
    // One variable can hold another, but a circle of them has to end.
    let mut out = text.to_owned();
    for _ in 0..8 {
        if !out.contains("${") {
            break;
        }
        let mut next = String::new();
        let mut rest = out.as_str();
        while let Some(i) = rest.find("${") {
            next.push_str(&rest[..i]);
            rest = &rest[i..];
            // Names that keep filling in more names must not fill the memory too.
            let Some(end) = rest.find('}').filter(|_| next.len() < 1 << 16) else {
                break;
            };
            let name = &rest[2..end];
            match variable(name, layer, part, board) {
                Some(v) => next.push_str(&v),
                None => next.push_str(&rest[..=end]),
            }
            rest = &rest[end + 1..];
        }
        next.push_str(rest);
        if next == out {
            break;
        }
        out = next;
    }
    out
}

fn variable(name: &str, layer: LayerId, part: Option<&Footprint>, board: &Board) -> Option<String> {
    if name == "LAYER" {
        let l = board.layers.get(layer.0 as usize)?;
        return Some(l.title.as_ref().unwrap_or(&l.name).to_string());
    }
    if let Some(f) = part {
        let (library, short) = f.library.split_once(':').unwrap_or(("", &f.library));
        let pad = |rest: &str| f.pads.iter().find(|p| Some(&*p.number) == rest.strip_suffix(')'));
        let net = |p: &Pad| {
            board
                .nets
                .get(p.net.0 as usize)
                .map_or("".into(), |n| n.name.to_string())
        };
        let found = match name {
            "REFERENCE" => Some(f.reference().to_owned()),
            "VALUE" => Some(f.value().to_owned()),
            "FOOTPRINT_LIBRARY" => Some(library.to_owned()),
            "FOOTPRINT_NAME" => Some(short.to_owned()),
            _ => match name.split_once('(') {
                Some(("NET_NAME", n)) => pad(n).map(net),
                Some(("SHORT_NET_NAME", n)) => pad(n).map(net).map(|n| n.rsplit('/').next().unwrap_or("").to_owned()),
                Some(("PIN_NAME", n)) => pad(n).map(|p| p.function.as_deref().unwrap_or("").to_owned()),
                _ => f
                    .properties
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name))
                    .map(|p| p.value.to_string()),
            },
        };
        if found.is_some() {
            return found;
        }
    }
    if let Some((reference, rest)) = name.split_once(':') {
        let f = board
            .footprints
            .iter()
            .find(|f| f.reference().eq_ignore_ascii_case(reference) || *f.uuid == *reference)?;
        return variable(rest, layer, Some(f), board);
    }
    let t = &board.title;
    let comment = name.strip_prefix("COMMENT").and_then(|n| n.parse::<usize>().ok());
    Some(match name {
        "TITLE" => t.title.to_string(),
        "ISSUE_DATE" => t.date.to_string(),
        "REVISION" => t.revision.to_string(),
        "COMPANY" => t.company.to_string(),
        "PAPER" => t.paper.to_string(),
        _ => t.comments.get(comment?.checked_sub(1)?)?.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> TextStyle {
        TextStyle {
            size: (MM, MM),
            thickness: Some(150_000),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Left,
            v: VAlign::Middle,
            face: None,
        }
    }

    #[test]
    fn the_font_is_whole() {
        assert_eq!(LINES.len(), 65487);
        // "JZ" is the space: from -8 to 8.
        assert!((glyph(0).width - 16.0 / 21.0).abs() < 1e-9);
        let h = glyph(glyph_index('H'));
        assert_eq!(h.strokes.len(), 3);
        let top = h.strokes.iter().flatten().map(|p| p[1]).fold(0.0, f64::min);
        assert!((top + 20.0 / 21.0).abs() < 1e-9, "{top}");
        assert_eq!(glyph_index('\u{10FFFF}'), glyph_index('?'));
    }

    #[test]
    fn markup_nests_and_leaves_loose_marks_alone() {
        assert_eq!(plain("~{RST}_A"), "RST_A");
        assert_eq!(plain("a^{b~{c}}d"), "abcd");
        assert_eq!(plain("1~2 ~{open"), "1~2 ~{open");
        let all = strokes("~{A}", &style());
        assert_eq!(all.len(), strokes("A", &style()).len() + 1);
    }

    #[test]
    fn alignment_moves_the_text() {
        let x = |h| {
            let s = strokes("HH", &TextStyle { h, ..style() });
            s.iter().flatten().map(|p| p[0]).fold(f64::MAX, f64::min)
        };
        assert!(x(HAlign::Left) > 0.0 && x(HAlign::Centre) < 0.0 && x(HAlign::Right) < x(HAlign::Centre));
        let y = |v| strokes("H\nH", &TextStyle { v, ..style() })[0][0][1];
        assert_eq!(strokes("H\n", &style()), strokes("H", &style()));
        assert!(y(VAlign::Top) > y(VAlign::Middle) && y(VAlign::Middle) > y(VAlign::Bottom));
    }

    #[test]
    fn variables_are_filled_in() {
        let mut board = Board::default();
        board.title.revision = "B".into();
        let f = |s| resolve(s, LayerId(0), None, &board);
        assert_eq!(f("rev ${REVISION}, ${NOBODY} ${open"), "rev B, ${NOBODY} ${open");
    }
}
