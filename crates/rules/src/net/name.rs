//! The name of a net as a condition of a rule has it.
//!
//! It is quoted twice: with `'` for the condition, and with `"` for the file around that.

use ecad_model::NetId;

use crate::expression::matches_wildcard;
use crate::facts::Facts;

/// The start of a condition that holds for one net.
const PROPERTY: &str = "A.NetName";
/// What the condition of a neck-down adds: only at a part, which is as near to "at a pad" as KiCad can say.
const AT_A_PART: &str = "&& A.intersectsCourtyard('*')";

/// The net that a condition is about when it is about nothing else, and whether only at a part.
pub(super) fn read(condition: &str) -> Option<(String, bool)> {
    let rest = condition.trim();
    let (property, rest) = rest.split_at_checked(PROPERTY.len())?;
    if !property.eq_ignore_ascii_case(PROPERTY) {
        return None;
    }
    let rest = rest.trim_start().strip_prefix("==")?.trim_start().strip_prefix('\'')?;
    let (name, rest) = quoted(rest)?;
    let blank_free = |text: &str| text.split_whitespace().collect::<String>();
    match rest.trim() {
        "" => Some((name, false)),
        rest if blank_free(rest) == blank_free(AT_A_PART) => Some((name, true)),
        _ => None,
    }
}

/// The text up to the closing quote, and what follows that.
fn quoted(source: &str) -> Option<(String, &str)> {
    let mut text = String::new();
    let mut from = 0;
    loop {
        let end = from + source[from..].find('\'')?;
        match source[from..end].strip_suffix('\\') {
            Some(before) => {
                text.push_str(before);
                text.push('\'');
                from = end + 1;
            }
            None => {
                text.push_str(&source[from..end]);
                return Some((text, &source[end + 1..]));
            }
        }
    }
}

/// The condition for a net, quoted for the file.
pub(super) fn condition(net: &str, at_a_part: bool) -> String {
    let more = if at_a_part {
        format!(" {AT_A_PART}")
    } else {
        String::new()
    };
    let name = net.replace('\'', "\\'");
    in_quotes(&format!("{PROPERTY} == '{name}'{more}"))
}

/// A text as a word of the file.
pub(super) fn in_quotes(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The names on the board that KiCad takes for this one: it does not tell small letters from capital ones, and `*` and
/// `?` stand for others.
pub(super) fn taken_for<'a>(net: &str, facts: &'a Facts) -> Vec<&'a str> {
    let pattern = net.to_lowercase();
    let names = facts.nets_in_lower_case();
    let mut nets: Vec<u32> = match pattern.contains(['*', '?']) {
        true => {
            let fitting = names.iter().filter(|(name, _)| matches_wildcard(&pattern, name));
            fitting.flat_map(|(_, nets)| nets).copied().collect()
        }
        false => names.get(&pattern).cloned().unwrap_or_default(),
    };
    // In the order of the board, so that a refusal names the same one each time.
    nets.sort_unstable();
    nets.into_iter().map(|net| facts.net_name(NetId(net))).collect()
}

/// Whether KiCad's rules have a way to write it.
pub(super) fn can_be_written(net: &str) -> bool {
    !net.contains("${") && !net.ends_with('\\')
}

/// Why no rule can be about this net alone, if none can.
pub(super) fn refusal(net: &str, facts: &Facts) -> Option<String> {
    if net.is_empty() {
        return Some("This copper has no net. Give it one first.".into());
    }
    if !can_be_written(net) {
        return Some(format!("KiCad's rules can't name the net {net}. Rename it first."));
    }
    let other = taken_for(net, facts).into_iter().find(|name| *name != net)?;
    Some(format!(
        "KiCad's rules can't tell {net} from {other}. Rename one of them first."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_comes_back_from_its_condition() {
        for net in [
            "GND",
            "/a b/{slash}C",
            "~{RST}",
            "it's",
            "say \"hi\"",
            r"a\b",
            r"a\'b",
            "µV_Ω",
            "a\tb",
        ] {
            for at_a_part in [false, true] {
                let written = condition(net, at_a_part);
                let lists = crate::custom::brackets::read(&written).unwrap();
                assert_eq!(
                    read(lists[0].word().unwrap()),
                    Some((net.to_owned(), at_a_part)),
                    "{written}"
                );
            }
        }
    }

    #[test]
    fn only_a_condition_about_one_net_is_read() {
        assert_eq!(read(" a.netname=='GND' "), Some(("GND".to_owned(), false)));
        for other in [
            "",
            "A.NetName == 'GND' || A.NetName == 'VCC'",
            "A.NetName != 'GND'",
            "B.NetName == 'GND'",
            "A.NetClass == 'GND'",
            "A.NetName == 'GND",
            "A.NetName == 'GND' && A.intersectsCourtyard('U1')",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }
}
