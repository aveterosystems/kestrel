//! Markup in texts: `~{...}` is a bar over, `^{...}` raised and `_{...}` lowered.
//!
//! Ported from KiCad's include/markup_parser.h.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

/// Text split at its markup.
#[derive(Debug, PartialEq)]
pub(crate) enum Node<'a> {
    Plain(&'a str),
    Mark(char, Vec<Node<'a>>),
}

impl Node<'_> {
    /// Adds the text this was read from.
    pub fn write(&self, out: &mut String) {
        match self {
            Node::Plain(text) => out.push_str(text),
            Node::Mark(mark, kids) => {
                out.extend([*mark, '{']);
                kids.iter().for_each(|kid| kid.write(out));
                out.push('}');
            }
        }
    }
}

/// How high letters stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Script {
    #[default]
    Line,
    /// Smaller, and above the line.
    Raised,
    /// Smaller, and below the line.
    Lowered,
}

/// Letters that are drawn alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece<'a> {
    pub text: &'a str,
    /// There is a bar over it.
    pub barred: bool,
    pub script: Script,
}

/// A line without its marks, for whoever draws it with other letters than those of this crate.
pub fn pieces(line: &str) -> Vec<Piece<'_>> {
    fn add<'a>(nodes: &[Node<'a>], barred: bool, script: Script, out: &mut Vec<Piece<'a>>) {
        for node in nodes {
            match node {
                Node::Plain("") => {}
                Node::Plain(text) => out.push(Piece { text, barred, script }),
                Node::Mark('~', kids) => add(kids, true, script, out),
                Node::Mark('^', kids) => add(kids, barred, Script::Raised, out),
                Node::Mark(_, kids) => add(kids, barred, Script::Lowered, out),
            }
        }
    }
    let mut out = vec![];
    add(&parse(line), false, Script::Line, &mut out);
    out
}

/// Only the letters of a line, such as `RESET` for `~{RESET}`.
pub fn plain(line: &str) -> String {
    pieces(line).iter().map(|piece| piece.text).collect()
}

pub(crate) fn parse(line: &str) -> Vec<Node<'_>> {
    nodes(line, 0).map(|found| found.0).unwrap_or_default()
}

/// Reads up to the closing brace when `depth` is above zero, and gives back what follows it.
fn nodes(mut s: &str, depth: u32) -> Option<(Vec<Node<'_>>, &str)> {
    let mut out = vec![];
    let mut i = 0;
    while let Some(&byte) = s.as_bytes().get(i) {
        if depth > 0 && byte == b'}' {
            out.push(Node::Plain(&s[..i]));
            return Some((out, &s[i + 1..]));
        }
        let open = s.as_bytes().get(i + 1) == Some(&b'{');
        if open && matches!(byte, b'~' | b'^' | b'_') && depth < 16 {
            match nodes(&s[i + 2..], depth + 1) {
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
mod tests {
    use super::*;

    #[test]
    fn pieces_say_how_they_are_drawn() {
        let piece = |text, barred, script| Piece { text, barred, script };
        let wanted = [
            piece("5V", false, Script::Line),
            piece("AON", false, Script::Lowered),
            piece("E", true, Script::Line),
            piece("N", true, Script::Raised),
        ];
        assert_eq!(pieces("5V_{AON}~{E^{N}}"), wanted);
    }

    #[test]
    fn markup_nests_and_leaves_loose_marks_alone() {
        for (text, words) in [
            ("~{RST}_A", "RST_A"),
            ("a^{b~{c}}d", "abcd"),
            ("1~2 ~{open", "1~2 ~{open"),
        ] {
            assert_eq!(plain(text), words);
        }
    }
}
