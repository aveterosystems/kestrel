//! What a sum can call by name.

use super::Value;
use super::Value::{Number, Text};

/// What a function gives, or `None` when there is none of this name and number of values.
// shortcut: dates, the state of the git folder, random numbers and series of resistors are not known, so
// texts with these stay as written. Port them when a board that uses them turns up.
pub(super) fn call(name: &str, values: Vec<Value>) -> Option<Value> {
    of_texts(name, &values).or_else(|| of_numbers(name, &values))
}

fn of_texts(name: &str, values: &[Value]) -> Option<Value> {
    let text = |n: usize| values.get(n).cloned().map(Value::text);
    let number = |n: usize| values.get(n).and_then(Value::number);
    // The first letter of the second value.
    let mark = || Some(text(1)?.chars().next().unwrap_or(' '));
    Some(match (name, values.len()) {
        ("format" | "fixed", 1..) => {
            let places = number(1).unwrap_or(2.0).clamp(0.0, 30.0) as usize;
            Text(format!("{:.places$}", number(0)?))
        }
        ("currency", 1..) => Text(format!("{}{:.2}", text(1).unwrap_or("$".into()), number(0)?)),
        ("upper", 1) => Text(text(0)?.to_ascii_uppercase()),
        ("lower", 1) => Text(text(0)?.to_ascii_lowercase()),
        ("concat", 2..) => Text(values.iter().cloned().map(Value::text).collect()),
        // As in KiCad, a text without the mark is before the first one as a whole and after it not at all.
        ("beforefirst", 2) => Text(text(0)?.split(mark()?).next().unwrap_or_default().to_owned()),
        ("beforelast", 2) => Text(
            text(0)?
                .rsplit_once(mark()?)
                .map_or("", |(before, _)| before)
                .to_owned(),
        ),
        ("afterfirst", 2) => Text(text(0)?.split_once(mark()?).map_or("", |(_, after)| after).to_owned()),
        ("afterlast", 2) => Text(text(0)?.rsplit(mark()?).next().unwrap_or_default().to_owned()),
        ("if", 3) => values[if number(0)? != 0.0 { 1 } else { 2 }].clone(),
        _ => return None,
    })
}

fn of_numbers(name: &str, values: &[Value]) -> Option<Value> {
    let values: Vec<f64> = values.iter().map(Value::number).collect::<Option<_>>()?;
    let sum = values.iter().sum::<f64>();
    let count = values.len() as f64;
    Some(Number(match (name, &values[..]) {
        ("abs", [a]) => a.abs(),
        ("sum", [_, ..]) => sum,
        ("avg", [_, ..]) => sum / count,
        ("min", [_, ..]) => values.iter().copied().fold(f64::INFINITY, f64::min),
        ("max", [_, ..]) => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ("round", [a]) => a.round(),
        ("round", [a, places, ..]) => {
            let scale = 10_f64.powi(places.clamp(-300.0, 300.0) as i32);
            (a * scale).round() / scale
        }
        ("floor", [a]) => a.floor(),
        ("ceil", [a]) => a.ceil(),
        ("sqrt", [a]) if *a >= 0.0 => a.sqrt(),
        ("pow", [a, b]) => a.powf(*b),
        // Two resistors side by side.
        ("shunt", [a, b]) => {
            if a + b > 0.0 {
                a * b / (a + b)
            } else {
                0.0
            }
        }
        ("db", [a]) if *a > 0.0 => 10.0 * a.log10(),
        ("dbv", [a]) if *a > 0.0 => 20.0 * a.log10(),
        ("fromdb", [a]) => 10_f64.powf(a / 10.0),
        ("fromdbv", [a]) => 10_f64.powf(a / 20.0),
        _ => return None,
    }))
}
