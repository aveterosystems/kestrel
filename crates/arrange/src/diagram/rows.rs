//! How high the boxes are and in which row each of their pins stands.
//!
//! A box is as high as all that stands beyond it, so that a signal between the two runs straight. No row between two
//! columns has pins of two signals, so no wire ever lies on another one.

use std::collections::{BTreeMap, BTreeSet};

use super::columns::Columns;
use super::signals::Signals;

/// The rows between two boxes in a column, for the name of the lower one and the file of the upper one.
const BETWEEN: i32 = 3;

/// An end of a signal: its place in [`Signals::all`], and its place there.
pub(super) type EndKey = (usize, usize);

/// Where the pin of an end stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PinPlace {
    /// The room between the columns that it looks into: 0 is that at the right of the middle one, and -1 that at its
    /// left.
    pub channel: i32,
    pub row: i32,
}

/// The rows of all boxes and pins.
#[derive(Clone, Debug, Default)]
pub(super) struct Rows {
    /// The first row of each box and the one that it ends at.
    pub boxes: Vec<(i32, i32)>,
    pub pins: BTreeMap<EndKey, PinPlace>,
    /// The column of each box.
    pub column: Vec<i32>,
}

/// Works out the rows. `head` is how many each box keeps for what it says.
pub(super) fn rows(signals: &Signals, columns: &Columns, head: i32) -> Rows {
    let mut placing = Placing {
        signals,
        columns,
        head,
        channels: channels(signals, columns),
        rows: Rows {
            boxes: vec![(0, 0); signals.boxes.len()],
            pins: BTreeMap::new(),
            column: columns.column.clone(),
        },
    };
    let mut top = placing.single();
    for &middle in &columns.middles {
        top = placing.place(middle, top) + BETWEEN;
    }
    placing.rows
}

/// The channel that each end looks into: towards the middle if somebody is there to join it, and else away from it.
fn channels(signals: &Signals, columns: &Columns) -> BTreeMap<EndKey, i32> {
    let mut channels = BTreeMap::new();
    for (s, signal) in signals.all.iter().enumerate() {
        for (e, end) in signal.ends.iter().enumerate() {
            let own = columns.column[end.on];
            let others = signal.ends.iter().filter(|other| other.on != end.on);
            let at = |column: i32| {
                others
                    .clone()
                    .filter(|other| columns.column[other.on] == column)
                    .count()
            };
            let (right, left) = (own, own - 1);
            let channel = match own.signum() {
                0 if at(-1) > at(1) => left,
                0 => right,
                1 if at(own - 1) + at(own) == 0 && at(own + 1) > 0 => right,
                1 => left,
                _ if at(own + 1) + at(own) == 0 && at(own - 1) > 0 => left,
                _ => right,
            };
            channels.insert((s, e), channel);
        }
    }
    channels
}

struct Placing<'a> {
    signals: &'a Signals,
    columns: &'a Columns,
    head: i32,
    channels: BTreeMap<EndKey, i32>,
    rows: Rows,
}

impl Placing<'_> {
    /// Boxes that share no signals stand above the others, side by side. Supplies are often among them, and those come
    /// first.
    fn single(&mut self) -> i32 {
        let single = &self.columns.single;
        let all = &self.columns.column;
        let first = all.iter().copied().min().unwrap_or(0);
        let last = all.iter().copied().max().unwrap_or(0);
        let wide = ((last - first + 1) as usize).max(single.len().min(3));
        let mut top = 0;
        for line in single.chunks(wide) {
            let mut bottom = top;
            for (&one, column) in line.iter().zip(first..) {
                // A signal that no other sheet has yet still has its pin.
                let ends = self.ends_on(one, 0);
                for (key, row) in ends.iter().zip(top + self.head..) {
                    self.rows.pins.insert(*key, PinPlace { channel: column, row });
                }
                let end = top + self.head + (ends.len() as i32).max(1);
                self.rows.boxes[one] = (top, end);
                self.rows.column[one] = column;
                bottom = bottom.max(end);
            }
            top = bottom + BETWEEN;
        }
        top
    }

    /// Places a box and all beyond it from a row on. Returns the row that this ends at.
    fn place(&mut self, one: usize, top: i32) -> i32 {
        let own = self.columns.column[one];
        let mut bottom = top + self.head + 1;
        if own != 0 {
            let inner = if own > 0 { own - 1 } else { own };
            for (n, key) in self.inner_ends(one, inner).into_iter().enumerate() {
                let row = top + self.head + n as i32;
                self.rows.pins.insert(key, PinPlace { channel: inner, row });
                bottom = bottom.max(row + 1);
            }
        }
        for step in [-1, 1].into_iter().filter(|step| own * step >= 0) {
            let channel = if step > 0 { own } else { own - 1 };
            let beyond = self.columns.beyond[one].iter().copied();
            let beyond: Vec<usize> = beyond
                .filter(|&other| self.columns.column[other] == own + step)
                .collect();
            let mut next = top;
            for &other in &beyond {
                let end = self.place(other, next);
                bottom = bottom.max(end);
                next = end + BETWEEN;
            }
            bottom = bottom.max(self.outer_pins(one, channel, top, &beyond));
        }
        self.rows.boxes[one] = (top, bottom);
        bottom
    }

    fn ends_on(&self, one: usize, channel: i32) -> Vec<EndKey> {
        let all = self.signals.all.iter().enumerate();
        let ends = all.flat_map(|(s, signal)| signal.ends.iter().enumerate().map(move |(e, end)| ((s, e), end.on)));
        let here = ends.filter(|(key, on)| *on == one && self.channels[key] == channel);
        here.map(|(key, _)| key).collect()
    }

    /// The ends of a box that look to the middle. Those that go to a box above come first, and those to one below last,
    /// so that few wires cross.
    fn inner_ends(&self, one: usize, channel: i32) -> Vec<EndKey> {
        let mut ends = self.ends_on(one, channel);
        let place = |other: usize| self.siblings(one).iter().position(|&sibling| sibling == other);
        let own = place(one).unwrap_or(0) as i32;
        let lean = |&(s, _): &EndKey| -> i32 {
            let others = self.signals.all[s].ends.iter().filter(|end| end.on != one);
            others
                .filter_map(|end| place(end.on))
                .map(|other| (other as i32 - own).signum())
                .sum()
        };
        ends.sort_by_key(|key| (lean(key), *key));
        ends
    }

    /// The boxes that stand beyond the same one on the same side, with itself.
    fn siblings(&self, one: usize) -> Vec<usize> {
        let mut groups = self.columns.beyond.iter();
        let group = groups.find(|group| group.contains(&one));
        let same_side = |&&other: &&usize| self.columns.column[other] == self.columns.column[one];
        group
            .map(|group| group.iter().filter(same_side).copied().collect())
            .unwrap_or_default()
    }

    /// Puts the pins that look away from the middle right across from those they join, and the others where no pin is.
    /// Returns the row after the last.
    fn outer_pins(&mut self, one: usize, channel: i32, top: i32, beyond: &[usize]) -> i32 {
        let across: BTreeMap<EndKey, PinPlace> = self
            .rows
            .pins
            .iter()
            .filter(|((s, e), place)| place.channel == channel && beyond.contains(&self.signals.all[*s].ends[*e].on))
            .map(|(key, place)| (*key, *place))
            .collect();
        let mut taken: BTreeSet<i32> = across.values().map(|place| place.row).collect();
        let (mut last, mut done) = (top, BTreeSet::new());
        for (s, e) in self.ends_on(one, channel) {
            let same = across.iter().filter(|((other, _), _)| *other == s);
            let straight = same.map(|(_, place)| place.row).min().filter(|_| done.insert(s));
            let row = straight.unwrap_or_else(|| {
                let free = (top + self.head..).find(|row| !taken.contains(row));
                free.unwrap_or(top + self.head)
            });
            taken.insert(row);
            last = last.max(row + 1);
            self.rows.pins.insert((s, e), PinPlace { channel, row });
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::PortShape;

    use super::super::columns::columns;
    use super::super::signals::{End, SheetBox, Signal};
    use super::*;

    /// Signals by the boxes they join, the first of which drives it.
    fn signals(boxes: usize, joins: &[&[usize]]) -> Signals {
        let signal = |(n, on): (usize, &&[usize])| Signal {
            name: format!("S{n}").into(),
            ends: on
                .iter()
                .enumerate()
                .map(|(place, &on)| End {
                    on,
                    name: Arc::from(format!("S{n}")),
                    shape: if place == 0 {
                        PortShape::Output
                    } else {
                        PortShape::Input
                    },
                })
                .collect(),
            was_apart: false,
        };
        Signals {
            boxes: (0..boxes)
                .map(|n| SheetBox {
                    child: n,
                    sheet: n + 1,
                    instance: n + 1,
                })
                .collect(),
            all: joins.iter().enumerate().map(signal).collect(),
        }
    }

    /// Whatever the circuit, no row of a channel has pins of two signals, and no two boxes of a column overlap.
    fn check(signals: &Signals) -> Rows {
        let rows = rows(signals, &columns(signals), 2);
        assert_eq!(
            rows.pins.len(),
            signals.all.iter().map(|signal| signal.ends.len()).sum::<usize>()
        );
        let mut used: BTreeMap<(i32, i32), usize> = BTreeMap::new();
        let mut places = BTreeSet::new();
        for ((s, e), place) in &rows.pins {
            assert_eq!(*used.entry((place.channel, place.row)).or_insert(*s), *s);
            let on = signals.all[*s].ends[*e].on;
            assert!(places.insert((on, place.channel, place.row)), "two pins in one place");
            let (top, bottom) = rows.boxes[on];
            assert!(top < place.row && place.row < bottom, "a pin off its box");
            assert!([rows.column[on], rows.column[on] - 1].contains(&place.channel));
        }
        for (one, a) in rows.boxes.iter().enumerate() {
            for (other, b) in rows.boxes.iter().enumerate().skip(one + 1) {
                let is_apart = rows.column[one] != rows.column[other] || a.1 + BETWEEN <= b.0 || b.1 + BETWEEN <= a.0;
                assert!(is_apart, "boxes {one} and {other}: {a:?} {b:?}");
            }
        }
        rows
    }

    #[test]
    fn signals_to_the_middle_run_straight() {
        let star = signals(4, &[&[0, 1], &[1, 0], &[0, 2], &[3, 0], &[3, 0], &[0, 1, 2, 3]]);
        let rows = check(&star);
        assert_eq!(rows.column[0], 0);
        assert!(rows.column[1..].contains(&-1) && rows.column[1..].contains(&1));
        for (s, signal) in star.all.iter().enumerate().take(5) {
            let row = |e: usize| rows.pins[&(s, e)].row;
            assert_eq!(row(0), row(1), "{}", signal.name);
        }
    }

    #[test]
    fn chains_and_boxes_without_signals_have_their_places() {
        let chain = check(&signals(6, &[&[0, 1], &[1, 2], &[2, 3], &[3, 4]]));
        assert_eq!(chain.column[4] - chain.column[0], 4);
        let alone = check(&signals(4, &[]));
        assert_eq!(alone.column, [0, 1, 2, 0]);
    }

    /// Many joins made up from a fixed row of numbers.
    #[test]
    fn no_two_signals_share_a_row() {
        let mut number = 7usize;
        let mut next = |below: usize| {
            number = (number * 1_103_515_245 + 12_345) % (1 << 31);
            (number >> 8) % below
        };
        for _ in 0..300 {
            let boxes = 2 + next(8);
            let joins: Vec<Vec<usize>> = (0..next(30))
                .map(|_| {
                    let on: BTreeSet<usize> = (0..2 + next(3)).map(|_| next(boxes)).collect();
                    on.into_iter().collect()
                })
                .collect();
            let joins: Vec<&[usize]> = joins.iter().map(Vec::as_slice).collect();
            check(&signals(boxes, &joins));
        }
    }
}
