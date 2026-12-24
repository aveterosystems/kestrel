//! Marks inside a text for bars, raised and lowered letters.

/// Text split at its markup: `~{...}` is a bar over, `^{...}` raised and `_{...}` lowered.
#[derive(Debug, PartialEq)]
pub(super) enum Node<'a> {
    Plain(&'a str),
    Mark(char, Vec<Node<'a>>),
}

/// Reads up to the closing brace when `depth` is above zero, and gives back what follows it.
pub(super) fn read(mut s: &str, depth: u32) -> Option<(Vec<Node<'_>>, &str)> {
    let mut out = vec![];
    let mut i = 0;
    while let Some(&byte) = s.as_bytes().get(i) {
        if depth > 0 && byte == b'}' {
            out.push(Node::Plain(&s[..i]));
            return Some((out, &s[i + 1..]));
        }
        let open = s.as_bytes().get(i + 1) == Some(&b'{');
        if open && matches!(byte, b'~' | b'^' | b'_') && depth < 16 {
            match read(&s[i + 2..], depth + 1) {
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
pub(super) fn plain(s: &str) -> String {
    pub(super) fn walk(nodes: &[Node], out: &mut String) {
        for n in nodes {
            match n {
                Node::Plain(s) => out.push_str(s),
                Node::Mark(_, kids) => walk(kids, out),
            }
        }
    }
    let mut out = String::new();
    walk(&read(s, 0).map(|m| m.0).unwrap_or_default(), &mut out);
    out
}
