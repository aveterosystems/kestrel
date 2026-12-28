//! The wires between the columns: level ones from the pins, and an upright one for each signal that needs it, in a track
//! of its own. A signal that shows up in several of the rooms between columns is joined by its name.

use std::collections::BTreeMap;

use super::rows::{EndKey, Rows};
use super::signals::Signals;

/// The pins of one signal between two columns.
#[derive(Clone, Debug)]
pub(super) struct Bundle {
    /// A place in [`Signals::all`].
    pub signal: usize,
    pub channel: i32,
    pub pins: Vec<EndKey>,
    /// Which of the upright tracks it has. `None` for a straight wire, and for a pin that a name joins.
    pub track: Option<i32>,
    /// Whether its first pin has a label.
    pub is_named: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Wires {
    pub bundles: Vec<Bundle>,
    /// How many tracks each channel has.
    pub tracks: BTreeMap<i32, i32>,
    /// The signals that names join.
    pub by_name: Vec<usize>,
}

pub(super) fn wires(signals: &Signals, rows: &Rows) -> Wires {
    let mut together: BTreeMap<(usize, i32), Vec<EndKey>> = BTreeMap::new();
    for (key, place) in &rows.pins {
        together.entry((key.0, place.channel)).or_default().push(*key);
    }
    let parts = |signal: usize| together.keys().filter(|(other, _)| *other == signal).count();
    let by_name: Vec<usize> = (0..signals.all.len()).filter(|&signal| parts(signal) > 1).collect();
    let bundles = together.iter().map(|(&(signal, channel), pins)| {
        let mut pins = pins.clone();
        pins.sort_by_key(|key| (rows.pins[key].row, rows.column[signals.all[key.0].ends[key.1].on]));
        Bundle {
            signal,
            channel,
            pins,
            track: None,
            is_named: by_name.contains(&signal),
        }
    });
    let mut bundles: Vec<Bundle> = bundles.collect();
    let tracks = give_tracks(&mut bundles, rows);
    Wires {
        bundles,
        tracks,
        by_name,
    }
}

/// Gives each bundle that spans several rows the first track that is free there.
fn give_tracks(bundles: &mut [Bundle], rows: &Rows) -> BTreeMap<i32, i32> {
    let mut ends: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    let span = |bundle: &Bundle| {
        let all = bundle.pins.iter().map(|key| rows.pins[key].row);
        (all.clone().min().unwrap_or(0), all.max().unwrap_or(0))
    };
    let mut order: Vec<&mut Bundle> = bundles.iter_mut().collect();
    order.sort_by_key(|bundle| span(bundle));
    for bundle in order {
        let (first, last) = span(bundle);
        if first == last {
            continue;
        }
        let tracks = ends.entry(bundle.channel).or_default();
        let free = tracks.iter().position(|&end| end < first);
        let track = free.unwrap_or(tracks.len());
        match free {
            Some(track) => tracks[track] = last,
            None => tracks.push(last),
        }
        bundle.track = Some(track as i32);
    }
    ends.into_iter()
        .map(|(channel, tracks)| (channel, tracks.len() as i32))
        .collect()
}
