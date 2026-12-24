//! The values between the brackets of a record.

use super::text::{is_name, past_list, past_text, skip, whole};
use super::value::Value;

/// How deep a list may go inside others. Deeper ones only come from damaged files.
const DEEPEST: usize = 16;

/// Reads values up to the bracket that closes the list, and moves past it.
pub(super) fn values<'a>(data: &'a [u8], i: &mut usize, depth: usize) -> Vec<Value<'a>> {
    let mut out = vec![];
    loop {
        *i = skip(data, *i);
        let Some(&c) = data.get(*i) else { return out };
        let from = *i;
        *i += 1;
        match c {
            b')' | b';' => return out,
            b'$' | b'*' => out.push(Value::None),
            b'#' => out.push(whole(data, i).map_or(Value::None, Value::Ref)),
            b'\'' => {
                *i = past_text(data, from);
                out.push(Value::Text(
                    &data[(from + 1).min(*i)..(*i - 1).max(from + 1).min(data.len())],
                ));
            }
            b'.' if !data.get(*i).is_some_and(u8::is_ascii_digit) => {
                while data.get(*i).is_some_and(|&c| is_name(c)) {
                    *i += 1;
                }
                out.push(Value::Word(&data[from + 1..*i]));
                *i += (data.get(*i) == Some(&b'.')) as usize;
            }
            b'(' if depth < DEEPEST => out.push(Value::List(values(data, i, depth + 1))),
            b'(' => {
                *i = past_list(data, from);
                out.push(Value::None);
            }
            b'0'..=b'9' | b'-' | b'+' | b'.' => out.push(number(data, from, i)),
            // The name in front of a value says nothing that its place does not.
            _ => {}
        }
    }
}

fn number<'a>(data: &[u8], from: usize, i: &mut usize) -> Value<'a> {
    let part = |c: &u8| matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'-' | b'+');
    while data.get(*i).is_some_and(part) {
        *i += 1;
    }
    let text = std::str::from_utf8(&data[from..*i]).ok();
    let number = text.and_then(|s| s.parse::<f64>().ok());
    number.filter(|n| n.is_finite()).map_or(Value::None, Value::Number)
}
