//! What items are called, by us and in KiCad's reports, so that findings can be compared.

use std::collections::HashSet;

use ecad_kicad::LoadedBoard;
use ecad_model::{TrackShape, to_mm};
use ecad_rules::{Item, ItemId};
use serde_json::Value;

/// What a finding is about: its kind, and the names of its items in order.
pub type Key = (String, Vec<String>);

pub fn key(kind: &str, mut names: Vec<String>) -> Key {
    names.sort();
    names.dedup();
    (kind.to_owned(), names)
}

/// Some files have no uuids. KiCad then makes them up, so the place is the only name left.
fn name_of_place(x: f64, y: f64) -> String {
    format!("{x:.4}, {y:.4}")
}

/// The words of a board's file, to know the uuids that are in it.
pub struct Words<'a>(HashSet<&'a str>);

impl<'a> Words<'a> {
    pub fn of(board: &'a str) -> Self {
        // The spaces only matter where uuids have no quotes, and there are far more of them.
        let is_end: fn(char) -> bool = match board.contains("(uuid \"") {
            true => |c| c == '"',
            false => |c| matches!(c, '"' | ' ' | ')'),
        };
        Self(board.split(is_end).collect())
    }
}

/// The name of an item that a report tells of.
pub fn name_in_report(item: &Value, board: &Words) -> String {
    match item["uuid"].as_str() {
        Some(uuid) if board.0.contains(uuid) => uuid.to_owned(),
        _ => name_of_place(item["pos"]["x"].as_f64().unwrap(), item["pos"]["y"].as_f64().unwrap()),
    }
}

/// The nets of what a report tells of, in brackets as KiCad does.
pub fn nets_in_report(item: &Value) -> String {
    let told = item["description"].as_str().unwrap();
    let net = told.split_once('[').and_then(|(_, rest)| rest.rsplit_once(']'));
    net.map_or("<no net>", |(net, _)| net).to_owned()
}

/// Our name for the net of an item, in the same way.
pub fn net_of(loaded: &LoadedBoard, id: ItemId) -> String {
    let net = id.find(&loaded.board).and_then(|item| item.net(&loaded.board));
    let name = net.map_or("", |net| &loaded.board.nets[net.0 as usize].name);
    if name.is_empty() { "<no net>" } else { name }.to_owned()
}

/// Our name for an item.
pub fn name_of(loaded: &LoadedBoard, id: ItemId) -> String {
    let item = id.find(&loaded.board).expect("an item of this board");
    let node = item.source().and_then(|src| loaded.tree.node(src));
    let uuid = node.and_then(|n| ["uuid", "tstamp"].iter().find_map(|name| n.get(name)?.arg(0)));
    let at = match item {
        Item::Track(track) => match track.shape {
            TrackShape::Line { start, .. } => start,
            TrackShape::Arc(arc) => arc.start,
        },
        Item::Via(v) => v.at,
        Item::Pad(f, p) => f.place.apply(p.at),
        Item::Footprint(f) => f.place.at,
        Item::Text(t, _) => item.placement().apply(t.at),
        _ => return uuid.map_or_else(|| format!("{id:?}"), |u| u.text().into_owned()),
    };
    let place = || name_of_place(to_mm(at.x), to_mm(at.y));
    // KiCad writes short ones out in full.
    let is_whole = |uuid: &std::borrow::Cow<str>| uuid.len() == 36;
    uuid.map(|u| u.text())
        .filter(is_whole)
        .map_or_else(place, |u| u.into_owned())
}
