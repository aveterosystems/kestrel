//! Lists in brackets, with the line each one starts on.

use super::Problem;

#[derive(Debug)]
pub(super) struct Item<'a> {
    pub line: usize,
    /// As written, with its quotes or brackets.
    pub source: &'a str,
    pub kind: Kind<'a>,
}

#[derive(Debug)]
pub(super) enum Kind<'a> {
    Word(String),
    List(Vec<Item<'a>>),
}

impl<'a> Item<'a> {
    pub fn word(&self) -> Option<&str> {
        match &self.kind {
            Kind::Word(word) => Some(word),
            Kind::List(_) => None,
        }
    }

    /// The word a list starts with.
    pub fn head(&self) -> Option<&str> {
        self.all().first()?.word()
    }

    /// What follows that word.
    pub fn rest(&self) -> &[Item<'a>] {
        self.all().get(1..).unwrap_or(&[])
    }

    fn all(&self) -> &[Item<'a>] {
        match &self.kind {
            Kind::Word(_) => &[],
            Kind::List(items) => items,
        }
    }

    /// The text after the first word up to the closing bracket, without quotes.
    pub fn text_after_head(&self) -> String {
        let after = self.all().first().map_or(0, |head| {
            head.source.as_ptr() as usize - self.source.as_ptr() as usize + head.source.len()
        });
        let text = self
            .source
            .get(after..self.source.len().saturating_sub(1))
            .unwrap_or("");
        text.replace('"', "").trim().to_owned()
    }
}

/// Lists that are still open, with where they start.
struct Open<'a> {
    line: usize,
    from: usize,
    items: Vec<Item<'a>>,
}

pub(super) fn read(source: &str) -> Result<Vec<Item<'_>>, Problem> {
    let mut open = vec![Open {
        line: 1,
        from: 0,
        items: Vec::new(),
    }];
    let (mut at, mut line) = (0, 1);
    loop {
        at = skip_blanks(source, at, &mut line);
        let Some(c) = source[at..].chars().next() else { break };
        let (from, first_line) = (at, line);
        let item = match c {
            '(' => {
                let items = Vec::new();
                open.push(Open { line, from, items });
                at += 1;
                continue;
            }
            ')' => {
                at += 1;
                let Some(list) = open.pop().filter(|_| !open.is_empty()) else {
                    return Err(Problem::new(line, "a bracket is closed that was never opened"));
                };
                Item {
                    line: list.line,
                    source: &source[list.from..at],
                    kind: Kind::List(list.items),
                }
            }
            _ => {
                let (word, length) = word(&source[at..]).ok_or_else(|| Problem::new(line, "a quote is not closed"))?;
                at += length;
                line += source[from..at].matches('\n').count();
                Item {
                    line: first_line,
                    source: &source[from..at],
                    kind: Kind::Word(word),
                }
            }
        };
        if let Some(around) = open.last_mut() {
            around.items.push(item);
        }
    }
    match open.pop() {
        Some(list) if open.is_empty() => Ok(list.items),
        Some(list) => Err(Problem::new(list.line, "a bracket is not closed")),
        None => Ok(Vec::new()),
    }
}

/// Goes past spaces, ends of lines and comments. Only a line that starts with `#` is a comment.
fn skip_blanks(source: &str, from: usize, line: &mut usize) -> usize {
    let (mut at, mut is_line_start) = (from, from == 0);
    while let Some(c) = source[at..].chars().next() {
        match c {
            '\n' => (at, *line, is_line_start) = (at + 1, *line + 1, true),
            '#' if is_line_start => at = source[at..].find('\n').map_or(source.len(), |end| at + end),
            c if c.is_whitespace() => at += c.len_utf8(),
            _ => break,
        }
    }
    at
}

/// The word that a text starts with, and how long it is as written. `None` when a quote does not end.
fn word(source: &str) -> Option<(String, usize)> {
    if let Some(rest) = source.strip_prefix('"') {
        return quoted(rest).map(|(text, length)| (text, length + 1));
    }
    let ends = |c: char| c.is_whitespace() || matches!(c, '(' | ')' | '"');
    let length = source.find(ends).unwrap_or(source.len());
    Some((source[..length].to_owned(), length))
}

/// The text up to the closing quote, and how far that is, with the quote.
fn quoted(source: &str) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut chars = source.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((text, at + 1)),
            '\\' => match chars.next()?.1 {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                // An escaped apostrophe is for the expression inside.
                '\'' => text.push_str("\\'"),
                other => text.push(other),
            },
            _ => text.push(c),
        }
    }
    None
}
