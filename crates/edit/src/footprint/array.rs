//! Pads in rows and grids, and numbering pads anew.

use std::f64::consts::TAU;
use std::sync::Arc;

use ecad_model::*;

use super::Item;
use super::command::{New, add, check};
use crate::Error;

/// The most pads one array makes, more than the largest BGA has.
const MOST: u32 = 10_000;

/// The order pads are numbered in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Left to right, then the next row down.
    Rows,
    /// Anticlockwise round their middle, from the top of the leftmost column, as SOIC, QFP and QFN pads are.
    Around,
}

/// The number `by` after `number`: its last digits counted on, keeping their width, so `A9` becomes `A10` and `07`
/// becomes `08`. A number that does not end in digits gets them.
pub fn next_number(number: &str, by: u32) -> Arc<str> {
    let digits = number.len() - number.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (stem, count) = number.split_at(number.len() - digits);
    match count.parse::<u64>() {
        Ok(n) => format!("{stem}{:0digits$}", n + u64::from(by)).into(),
        Err(_) if by == 0 => number.into(),
        Err(_) => format!("{stem}{by}").into(),
    }
}

/// Copies of a pad in a grid. The pad itself is the first, and is selected with the copies.
pub(super) fn array(
    f: &mut Footprint,
    pad: Item,
    (columns, rows): (u32, u32),
    pitch: Point,
) -> Result<Vec<Item>, Error> {
    check(f, &[pad])?;
    let Item::Pad(n) = pad else {
        return Err(Error::Unfit("Choose a pad to repeat."));
    };
    if columns == 0 || rows == 0 || columns.saturating_mul(rows) > MOST {
        return Err(Error::Unfit("An array has from 1 to 10,000 pads."));
    }
    if (columns > 1 && pitch.x == 0) || (rows > 1 && pitch.y == 0) {
        return Err(Error::Unfit(
            "Pads side by side need a pitch, or they would be on top of each other.",
        ));
    }
    let first = f.pads[n as usize].clone();
    let places = (0..rows).flat_map(|r| (0..columns).map(move |c| (c, r))).skip(1);
    let copies = places.zip(1..).map(|((c, r), count)| {
        let mut copy = first.clone();
        copy.at = first.at + Point::new(i64::from(c) * pitch.x, i64::from(r) * pitch.y);
        copy.number = next_number(&first.number, count);
        New::Pad(Box::new(copy))
    });
    let mut selected = vec![pad];
    selected.extend(add(f, copies.collect())?);
    Ok(selected)
}

/// Numbers the selected pads from `first` on, in `order`.
pub(super) fn renumber(f: &mut Footprint, items: &[Item], first: &str, order: Order) -> Result<(), Error> {
    check(f, items)?;
    let mut pads: Vec<usize> = items
        .iter()
        .filter_map(|i| match i {
            Item::Pad(n) => Some(*n as usize),
            _ => None,
        })
        .collect();
    if pads.is_empty() {
        return Err(Error::Unfit("Select the pads to number."));
    }
    pads.sort_unstable();
    pads.dedup();
    let at: Vec<Point> = pads.iter().map(|&n| f.pads[n].at).collect();
    let mut ranked: Vec<(usize, Point)> = pads.into_iter().zip(at.iter().copied()).collect();
    match order {
        Order::Rows => ranked.sort_by_key(|(_, p)| (p.y, p.x)),
        Order::Around => {
            let key = around(&at);
            ranked.sort_by(|a, b| key(a.1).total_cmp(&key(b.1)));
        }
    }
    for (count, (n, _)) in (0..).zip(ranked) {
        f.pads[n].number = next_number(first, count);
    }
    Ok(())
}

/// How far anticlockwise round the middle of `all` a place is, as the eye sees it, from the top of the leftmost
/// column. What stands in the middle, such as an exposed pad, comes last.
fn around(all: &[Point]) -> impl Fn(Point) -> f64 + use<> {
    let count = all.len().max(1) as f64;
    let middle = all
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.x as f64, y + p.y as f64));
    let middle = (middle.0 / count, middle.1 / count);
    let start = all.iter().min_by_key(|p| (p.x, p.y)).copied().unwrap_or(Point::ZERO);
    // Up is less y on the drawing, so y turns round for the angle the eye sees.
    let angle = move |p: Point| (middle.1 - p.y as f64).atan2(p.x as f64 - middle.0);
    let from = angle(start);
    move |p: Point| {
        let away = (p.x as f64 - middle.0).hypot(p.y as f64 - middle.1);
        if away < 1.0 {
            f64::INFINITY
        } else {
            (angle(p) - from).rem_euclid(TAU)
        }
    }
}
