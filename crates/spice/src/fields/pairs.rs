//! The lists in `Sim.Params` and `Sim.Pins`.
//!
//! Ported from KiCad: eeschema/sim/sim_model_serializer.cpp, sim_model_serializer.h.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

/// The parameters of `Sim.Params`, in order: `name=value`, `name="a value"`, or a flag alone,
/// which stands for `name=1`. `None` when the text is not such a list.
pub(crate) fn params(text: &str) -> Option<Vec<(String, String)>> {
    let mut all = vec![];
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let (pair, after) = param(rest)?;
        all.push(pair);
        // Pairs are apart by spaces; one straight after a quote is not allowed.
        if !after.is_empty() && !after.starts_with(char::is_whitespace) {
            return None;
        }
        rest = after.trim_start();
    }
    Some(all)
}

/// `Sim.Pins` as pairs of a symbol's pin number and the pin of the model, such as `1=+ 2=-`.
/// `None` when a word is not such a pair.
pub(crate) fn pins(text: &str) -> Option<Vec<(String, String)>> {
    let pair = |word: &str| {
        let (number, name) = word.split_once('=')?;
        (!number.is_empty() && !name.is_empty()).then(|| (number.to_owned(), name.to_owned()))
    };
    text.split_whitespace().map(pair).collect()
}

/// The flags of VDMOS and BSIM1 models, which take no value.
const FLAGS: [&str; 3] = ["off", "thermal", "xpart"];

fn param(text: &str) -> Option<((String, String), &str)> {
    for flag in FLAGS {
        let is_flag = text.len() >= flag.len()
            && text[..flag.len()].eq_ignore_ascii_case(flag)
            && !text[flag.len()..].starts_with(|c: char| c.is_ascii_alphanumeric());
        if is_flag {
            return Some(((flag.to_owned(), "1".to_owned()), &text[flag.len()..]));
        }
    }
    let name_end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    let name = &text[..name_end];
    let starts_well = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    // Spaces may stand on either side of the `=`.
    let after = text[name_end..]
        .trim_start()
        .strip_prefix('=')
        .filter(|_| starts_well)?
        .trim_start();
    let (value, rest) = match after.strip_prefix('"') {
        Some(quoted) => quoted_value(quoted)?,
        None => {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (after[..end].to_owned(), &after[end..])
        }
    };
    if value.is_empty() && !after.starts_with('"') {
        return None;
    }
    Some(((name.to_owned(), value), rest))
}

/// What is between quotes, with `\"` and `\\` taken as the character they stand for.
fn quoted_value(text: &str) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((value, &text[at + 1..])),
            '\\' if text[at + 1..].starts_with(['"', '\\']) => {
                let (_, escaped) = chars.next()?;
                value.push(escaped);
            }
            _ => value.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn params_take_quotes_and_flags() {
        let read = params(r#"dc=0 ampl=1 r="1k" pwl="0 0 1m 1" off"#).unwrap();
        let expected = [
            ("dc", "0"),
            ("ampl", "1"),
            ("r", "1k"),
            ("pwl", "0 0 1m 1"),
            ("off", "1"),
        ];
        assert_eq!(read, pairs(&expected));
        assert_eq!(params(r#"v="say \"hi\"""#).unwrap(), pairs(&[("v", "say \"hi\"")]));
        assert_eq!(params("r='TIME > 350m ? 8 : 89'"), None);
        assert_eq!(params("").unwrap(), vec![]);
        assert_eq!(
            params("freq = 317k dtime =50n").unwrap(),
            pairs(&[("freq", "317k"), ("dtime", "50n")])
        );
        assert_eq!(params("=5"), None);
        assert_eq!(params("a=\"open"), None);
    }

    #[test]
    fn pins_are_pairs() {
        assert_eq!(pins("1=+ 2=-").unwrap(), pairs(&[("1", "+"), ("2", "-")]));
        assert_eq!(pins("  ").unwrap(), vec![]);
        assert_eq!(pins("1 2"), None);
    }
}
