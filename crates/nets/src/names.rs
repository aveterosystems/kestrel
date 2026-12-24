//! Net names as KiCad keeps them, with some characters written as words, and as they are shown.
//!
//! Ported from KiCad: common/project/net_settings.cpp and common/string_utils.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Copyright (C) 2020 CERN

/// A name as it is kept in a net: `/` only ever splits sheets.
pub(crate) fn escape(s: &str) -> String {
    s.replace('/', "{slash}").replace(['\n', '\r'], "")
}

/// A name as it is shown.
pub fn unescape(s: &str) -> String {
    let mut open = vec![];
    // Where the brace opened at each place closes.
    let mut closes = std::collections::HashMap::new();
    for (i, c) in s.bytes().enumerate() {
        match c {
            b'{' => open.push(i),
            b'}' => {
                if let Some(o) = open.pop() {
                    closes.insert(o, i);
                }
            }
            _ => {}
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some(next) = s[at..].find('{') {
        let open = at + next;
        let before = s[at..open].chars().next_back();
        out.push_str(&s[at..open]);
        let Some(&close) = closes.get(&open) else {
            out.push('{');
            at = open + 1;
            continue;
        };
        let token = &s[open + 1..close];
        let known = character(token).filter(|_| !matches!(before, Some('$' | '~' | '^' | '_')));
        match known {
            Some(k) => {
                out.push_str(k);
                at = close + 1;
            }
            None => {
                out.push('{');
                at = open + 1;
            }
        }
    }
    out.push_str(&s[at..]);
    out
}

/// What a word between braces stands for.
fn character(word: &str) -> Option<&'static str> {
    Some(match word {
        "dblquote" => "\"",
        "quote" => "'",
        "lt" => "<",
        "gt" => ">",
        "backslash" => "\\",
        "slash" => "/",
        "bar" => "|",
        "comma" => ",",
        "colon" => ":",
        "space" => " ",
        "dollar" => "$",
        "tab" => "\t",
        "return" => "\n",
        "brace" => "{",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_escaped_and_back() {
        assert_eq!(escape("I/O\n"), "I{slash}O");
        assert_eq!(unescape("I{slash}O ~{RST{slash}} {x} {open"), "I/O ~{RST/} {x} {open");
        assert_eq!(unescape("~{slash}"), "~{slash}");
        assert_eq!(unescape(&"{".repeat(100_000)).len(), 100_000);
    }
}
