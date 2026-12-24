//! Lays lists out over lines as KiCad does.
//!
//! Ported from KiCad's `common/io/kicad/kicad_io_utils.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

/// Points stay on one line up to here.
const XY_COLUMN: usize = 99;

/// Words go on to a new line from here.
const WRAP_COLUMN: usize = 72;

struct Layout {
    out: Vec<u8>,
    /// How deep the outermost list is.
    depth: usize,
    /// How deep the text is now.
    level: usize,
    column: usize,
    /// The last byte that was not space outside a string.
    last: u8,
    in_xy: bool,
    /// Whether the space before the next word is written already.
    spaced: bool,
    /// Whether the words of this list went on to a new line.
    wrapped: bool,
}

/// Lays a list out over lines, for a place that is already `depth` lists deep.
pub(crate) fn prettify(source: &str, depth: usize) -> String {
    let bytes = source.as_bytes();
    let mut layout = Layout {
        out: Vec::with_capacity(source.len() * 2),
        depth,
        level: depth,
        column: depth,
        last: 0,
        in_xy: false,
        spaced: false,
        wrapped: false,
    };
    let (mut quoted, mut slashes) = (false, 0);
    for (i, &byte) in bytes.iter().enumerate() {
        if is_space(byte) && !quoted {
            let next = bytes[i..].iter().copied().find(|&b| !is_space(b));
            layout.space(next.unwrap_or(0));
            continue;
        }
        layout.spaced = false;
        match byte {
            b'(' if !quoted => layout.open(bytes[i..].starts_with(b"(xy ")),
            b')' if !quoted => layout.close(),
            _ => {
                if byte == b'\\' {
                    slashes += 1;
                } else {
                    if byte == b'"' && slashes % 2 == 0 {
                        quoted = !quoted;
                    }
                    slashes = 0;
                }
                layout.out.push(byte);
                layout.column += 1;
            }
        }
        layout.last = byte;
    }
    String::from_utf8(layout.out).unwrap_or_else(|_| source.to_owned())
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

impl Layout {
    fn new_line(&mut self) {
        self.out.push(b'\n');
        self.out.resize(self.out.len() + self.level, b'\t');
        self.column = self.level;
    }

    /// Space before `next`, which is only kept between words.
    fn space(&mut self, next: u8) {
        let between_words = self.last != b'(' && next != b')' && next != b'(';
        if self.spaced || self.level <= self.depth || !between_words {
            return;
        }
        if self.in_xy || self.column < WRAP_COLUMN {
            self.out.push(b' ');
            self.column += 1;
        } else {
            self.new_line();
            self.wrapped = true;
        }
        self.spaced = true;
    }

    fn open(&mut self, is_xy: bool) {
        if self.in_xy && is_xy && self.column < XY_COLUMN {
            self.out.push(b' ');
            self.column += 1;
        } else if !self.out.is_empty() {
            self.new_line();
        }
        self.out.push(b'(');
        self.column += 1;
        self.in_xy = is_xy;
        self.level += 1;
    }

    fn close(&mut self) {
        self.level = self.level.saturating_sub(1);
        if self.last == b')' || self.wrapped {
            self.new_line();
            self.wrapped = false;
        }
        self.out.push(b')');
        self.column += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_follows_kicad() {
        let zone = "(zone (net 1) (polygon (pts (xy 1 2) (xy 3 4))) (name \"a (b\"))";
        let want = "(zone\n\t\t(net 1)\n\t\t(polygon\n\t\t\t(pts\n\t\t\t\t(xy 1 2) (xy 3 4)\n\t\t\t)\n\t\t)\n\t\t(name \"a (b\")\n\t)";
        assert_eq!(prettify(zone, 1), want);
    }
}
