//! Sets one line of text, letter by letter.

use ecad_model::*;

use super::{
    glyph, glyph_index,
    markup::{self, Node},
};

/// How far a line runs, up to where the next letter would start.
pub(super) fn measure(line: &str, style: &TextStyle) -> i64 {
    Pen { style, out: None }.line(line, [0, 0])[0]
}

/// Adds the strokes of a line that starts at a place.
pub(super) fn write(line: &str, style: &TextStyle, at: [i64; 2], out: &mut Vec<Vec<[f64; 2]>>) {
    let out = Some(out);
    Pen { style, out }.line(line, at);
}

struct Pen<'a> {
    style: &'a TextStyle,
    out: Option<&'a mut Vec<Vec<[f64; 2]>>>,
}

impl Pen<'_> {
    fn line(&mut self, line: &str, at: [i64; 2]) -> [i64; 2] {
        let nodes = markup::read(line, 0).map(|m| m.0).unwrap_or_default();
        self.nodes(&nodes, at, ' ')
    }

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
                _ => cursor[0] += self.letter(c, cursor, size),
            }
            count += 1;
        }
        [cursor[0], start[1]]
    }

    /// Writes one letter and gives its width.
    fn letter(&mut self, c: char, at: [i64; 2], size: [f64; 2]) -> i64 {
        let g = glyph(glyph_index(c));
        if let Some(out) = &mut self.out {
            let tilt = if self.style.italic { 0.125 } else { 0.0 };
            let place = |&[x, y]: &[f64; 2]| {
                let y = y * size[1];
                [x * size[0] - y * tilt + at[0] as f64, y + at[1] as f64]
            };
            out.extend(g.strokes.iter().map(|s| s.iter().map(place).collect()));
        }
        (g.width * size[0]).round() as i64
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
