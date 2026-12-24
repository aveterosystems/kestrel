//! Aperture macros: their sums, and the shapes they make.

use i_overlay::core::overlay_rule::OverlayRule;

use super::areas::{self, Ring, Spot};
use super::contour;

pub struct Macro {
    /// One primitive or assignment each, without the `*`.
    pub blocks: Vec<String>,
}

/// The picture of a macro called with these numbers, around 0, 0, in nanometres.
pub fn picture(wanted: &Macro, given: &[f64], unit: f64, faults: &mut Vec<String>) -> Vec<Ring> {
    let mut values = given.to_vec();
    let mut now: Vec<Ring> = vec![];
    for block in &wanted.blocks {
        if block.starts_with('0') {
            continue;
        }
        if let Some((name, sum)) = block.strip_prefix('$').and_then(|b| b.split_once('=')) {
            let index: usize = name.parse().unwrap_or(1);
            values.resize(values.len().max(index), 0.0);
            values[index - 1] = value(sum, &values);
            continue;
        }
        let fields: Vec<f64> = block.split(',').map(|f| value(f, &values)).collect();
        let Some((dark, shapes)) = primitive(&fields, unit, faults) else {
            faults.push(format!("primitive {block} is not understood"));
            continue;
        };
        let rule = if dark {
            OverlayRule::Union
        } else {
            OverlayRule::Difference
        };
        now = areas::combine(&now, &shapes, rule);
    }
    now
}

fn primitive(f: &[f64], unit: f64, faults: &mut Vec<String>) -> Option<(bool, Vec<Ring>)> {
    let at = |i: usize| f.get(i).copied();
    let turned = |points: Vec<Spot>, angle: f64| {
        let (s, c) = angle.to_radians().sin_cos();
        areas::ring(
            points
                .into_iter()
                .map(|(x, y)| ((x * c - y * s) * unit, (x * s + y * c) * unit)),
        )
    };
    let dark = at(1)? != 0.0;
    let shape = match at(0)? as u32 {
        1 => {
            let middle = turned(vec![(at(3)?, at(4)?)], at(5).unwrap_or(0.0));
            areas::disc((middle[0].x as f64, middle[0].y as f64), at(2)? * unit)
        }
        4 => {
            let count = at(2)? as usize;
            if count > 5000 {
                faults.push(format!("a macro outline has {count} corners"));
            }
            let points: Vec<Spot> = f.get(3..3 + 2 * count + 2)?.chunks(2).map(|p| (p[0], p[1])).collect();
            if points.first() != points.last() {
                faults.push("a macro outline is not closed".into());
            }
            let whole: Vec<_> = points.iter().map(|p| (whole(p.0 * unit), whole(p.1 * unit))).collect();
            faults.extend(
                contour::faults(&whole)
                    .into_iter()
                    .map(|f| format!("macro outline: {f}")),
            );
            turned(points[..count].to_vec(), at(3 + 2 * count + 2)?)
        }
        20 => {
            let (width, a, b) = (at(2)?, (at(3)?, at(4)?), (at(5)?, at(6)?));
            let long = (b.0 - a.0).hypot(b.1 - a.1);
            if long == 0.0 {
                return Some((dark, vec![]));
            }
            let (x, y) = ((b.1 - a.1) / long * width / 2.0, (a.0 - b.0) / long * width / 2.0);
            let corners = [
                (a.0 + x, a.1 + y),
                (b.0 + x, b.1 + y),
                (b.0 - x, b.1 - y),
                (a.0 - x, a.1 - y),
            ];
            turned(corners.to_vec(), at(7)?)
        }
        21 => {
            let (w, h, x, y) = (at(2)? / 2.0, at(3)? / 2.0, at(4)?, at(5)?);
            turned(
                vec![(x - w, y - h), (x + w, y - h), (x + w, y + h), (x - w, y + h)],
                at(6)?,
            )
        }
        _ => return None,
    };
    Some((dark, vec![shape]))
}

fn whole(v: f64) -> i64 {
    v.round() as i64
}

/// Works out sums such as `$1+$1`, `0-$2` and `(1.5x$3)/2`.
pub fn value(sum: &str, values: &[f64]) -> f64 {
    let mut left = sum.trim();
    let out = terms(&mut left, values);
    if left.is_empty() { out } else { f64::NAN }
}

fn terms(left: &mut &str, values: &[f64]) -> f64 {
    let mut out = factors(left, values);
    while let Some(sign) = left.chars().next().filter(|c| "+-".contains(*c)) {
        *left = &left[1..];
        let next = factors(left, values);
        out += if sign == '+' { next } else { -next };
    }
    out
}

fn factors(left: &mut &str, values: &[f64]) -> f64 {
    let mut out = atom(left, values);
    while let Some(sign) = left.chars().next().filter(|c| "xX/".contains(*c)) {
        *left = &left[1..];
        let next = atom(left, values);
        out = if sign == '/' { out / next } else { out * next };
    }
    out
}

fn atom(left: &mut &str, values: &[f64]) -> f64 {
    let sum: &str = left;
    if let Some(rest) = sum.strip_prefix('-') {
        *left = rest;
        return -atom(left, values);
    }
    if let Some(rest) = sum.strip_prefix('+') {
        *left = rest;
        return atom(left, values);
    }
    if let Some(rest) = sum.strip_prefix('(') {
        *left = rest;
        let out = terms(left, values);
        *left = left.strip_prefix(')').unwrap_or("?");
        return out;
    }
    let variable = sum.strip_prefix('$');
    let digits = variable.unwrap_or(sum);
    let end = digits
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(digits.len());
    let (number, rest) = digits.split_at(end);
    *left = rest;
    match variable {
        // A number that is not given is zero.
        Some(_) => number
            .parse()
            .ok()
            .and_then(|n: usize| values.get(n - 1))
            .copied()
            .unwrap_or(0.0),
        None => number.parse().unwrap_or(f64::NAN),
    }
}

#[test]
fn sums_follow_the_usual_order() {
    let values = [1.5, 2.0];
    for (sum, result) in [
        ("$1+$1", 3.0),
        ("0-$2", -2.0),
        ("1+$2x3", 7.0),
        ("(1+$2)x3/2", 4.5),
        ("$9", 0.0),
        ("-.5", -0.5),
    ] {
        assert_eq!(value(sum, &values), result, "{sum}");
    }
    assert!(value("1+a", &values).is_nan());
}
