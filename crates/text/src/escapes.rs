//! Characters that a file holds as a word in braces, such as `{slash}`.
//!
//! Ported from UnescapeString in KiCad's common/string_utils.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

const ESCAPES: [(&str, &str); 14] = [
    ("dblquote", "\""),
    ("quote", "'"),
    ("lt", "<"),
    ("gt", ">"),
    ("backslash", "\\"),
    ("slash", "/"),
    ("bar", "|"),
    ("comma", ","),
    ("colon", ":"),
    ("space", " "),
    ("dollar", "$"),
    ("tab", "\t"),
    ("return", "\n"),
    ("brace", "{"),
];

/// The text as it is shown, with `/` for `{slash}` and so on.
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let before = &rest[..open];
        out.push_str(before);
        rest = &rest[open + 1..];
        let word = |(name, _): &&(&str, &str)| rest.strip_prefix(name).is_some_and(|r| r.starts_with('}'));
        // After these a brace belongs to a variable or to markup.
        let known = ESCAPES
            .iter()
            .find(word)
            .filter(|_| !before.ends_with(['$', '~', '^', '_']));
        if let Some((name, character)) = known {
            out.push_str(character);
            rest = &rest[name.len() + 1..];
        } else {
            out.push('{');
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_are_undone_but_not_in_markup() {
        for (text, shown) in [
            ("{dblquote}A{slash}B{dblquote}", "\"A/B\""),
            ("~{slash} ${lt}", "~{slash} ${lt}"),
            ("I{slash}O ~{RST{slash}} {x} {open", "I/O ~{RST/} {x} {open"),
            ("{A{comma}{B", "{A,{B"),
            ("{dollar}{slash}", "$/"),
        ] {
            assert_eq!(unescape(text), shown);
        }
    }
}
