//! The netlist for testing a bare board, in IPC-D-356A: every pad and via with its net, place, size and hole, so that
//! a flying probe can tell opens from shorts.
//!
//! What goes in follows IPC356D_WRITER as kicad-cli 10.0.0 writes it, from KiCad's
//! pcbnew/exporters/export_d356.cpp.
//! Copyright (C) 2011-2013 Lorenzo Marcantonio <l.marcantonio@logossrl.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use ecad_model::{Board, LayerId, LayerSet, NetId, Nm, PadKind, PadShape, Point};

use crate::image::is_bare_hole;
use crate::options::Options;

/// What a net with no name is called.
const NO_NET: &str = "N/C";
/// The longest net name a record has room for.
const NAME_ROOM: usize = 14;

/// The whole file.
pub(crate) fn document(board: &Board, options: &Options) -> String {
    let mut records = vias(board, options);
    records.extend(pads(board, options.origin));
    let mut out = String::from("P  CODE 00\nP  UNITS CUST 0\nP  arrayDim   N\n");
    let mut names = Names::default();
    for record in &records {
        let net = names.of(board, record.net);
        record.write(&net, &mut out);
    }
    out.push_str("999\n");
    out
}

/// One pad or via.
struct Record<'a> {
    net: NetId,
    part: &'a str,
    pin: &'a str,
    /// A via, which is only reached from the middle of a net.
    is_midpoint: bool,
    /// Its smaller width, or 0 for none.
    drill: Nm,
    is_surface: bool,
    is_unplated: bool,
    /// 0 for both sides, else the copper layer it is reached from, counted from 1 at the top.
    access: usize,
    at: Point,
    size: (Nm, Nm),
    /// Degrees, from 0 to 359.
    rotation: i64,
    /// 1 when the top is covered, 2 the bottom, 3 both.
    mask: u8,
}

impl Record<'_> {
    fn write(&self, net: &str, out: &mut String) {
        let code = match (self.is_surface, self.is_unplated) {
            (true, _) => 327,
            (false, true) => 367,
            // A via that does not go through.
            _ if self.is_midpoint && self.access != 0 => 307,
            (false, false) => 317,
        };
        let dash = if self.pin.is_empty() { ' ' } else { '-' };
        let midpoint = if self.is_midpoint { 'M' } else { ' ' };
        let _ = write!(
            out,
            "{code:03}{net:<14.14}   {:<6.6}{dash}{:<4.4}{midpoint}",
            self.part, self.pin
        );
        if self.drill != 0 {
            let plated = if self.is_unplated { 'U' } else { 'P' };
            let _ = write!(out, "D{:04}{plated}", decimils(self.drill, 9999));
        } else {
            out.push_str("      ");
        }
        let _ = writeln!(
            out,
            "A{:02}X{:+07}Y{:+07}X{:04}Y{:04}R{:03}S{}",
            self.access,
            decimils(self.at.x, 999_999),
            decimils(self.at.y, 999_999),
            decimils(self.size.0, 9999),
            decimils(self.size.1, 9999),
            self.rotation,
            self.mask,
        );
    }
}

fn vias<'a>(board: &'a Board, options: &Options) -> Vec<Record<'a>> {
    let copper: Vec<LayerId> = board.copper().collect();
    let records = board.vias.iter().map(|via| {
        let span = [via.span.0, via.span.1].map(|l| copper.iter().position(|&c| c == l).map_or(0, |i| i + 1));
        let access = match span {
            [1, last] if last == copper.len() => 0,
            [1, _] => 1,
            [_, last] if last == copper.len() => last,
            [first, _] => first,
        };
        let cover = via.cover.or(board.cover);
        let [top, bottom] = cover.tented.map(|side| options.tented.or(side).unwrap_or(true));
        Record {
            net: via.net,
            part: "VIA",
            pin: "",
            is_midpoint: true,
            drill: via.drill,
            is_surface: false,
            is_unplated: false,
            access,
            at: from(options.origin, via.at),
            size: (via.size, 0),
            rotation: 0,
            mask: u8::from(top) | (u8::from(bottom) << 1),
        }
    });
    records.collect()
}

fn pads(board: &Board, origin: Point) -> Vec<Record<'_>> {
    let copper: Vec<LayerId> = board.copper().collect();
    let mut out = vec![];
    for part in board.footprints.iter() {
        for pad in &part.pads {
            // The board lists no copper for a bare hole, where its file does.
            let Some(access) = access(&copper, pad.layers).or(is_bare_hole(pad).then_some(0)) else {
                continue;
            };
            let has_mask = |name: &str| board.layer(name).is_some_and(|l| pad.layers.contains(l));
            let mask = 3 & !(u8::from(has_mask("F.Mask")) | (u8::from(has_mask("B.Mask")) << 1));
            let drill = pad.drill.map_or(0, |(w, h)| w.min(h));
            let height = if pad.shape == PadShape::Circle { 0 } else { pad.size.1 };
            let rotation = -pad.angle as i64;
            out.push(Record {
                net: pad.net,
                part: part.reference(),
                // An unplated hole has no pin, whatever its number.
                pin: if pad.kind == PadKind::Unplated { "" } else { &pad.number },
                is_midpoint: false,
                drill,
                is_surface: matches!(pad.kind, PadKind::Smd | PadKind::Edge),
                is_unplated: pad.kind == PadKind::Unplated,
                access,
                at: from(origin, part.place.apply(pad.at)),
                size: (pad.size.0, height),
                rotation: if rotation < 0 { rotation + 360 } else { rotation },
                mask,
            });
        }
    }
    out
}

/// Where a pad is reached from, or `None` for one without copper.
fn access(copper: &[LayerId], layers: LayerSet) -> Option<usize> {
    let on: Vec<usize> = (0..copper.len()).filter(|&i| layers.contains(copper[i])).collect();
    let last = copper.len().checked_sub(1)?;
    match (on.first()?, on.contains(&last)) {
        (0, true) => Some(0),
        (0, false) => Some(1),
        (_, true) => Some(copper.len()),
        (&first, false) => Some(first + 1),
    }
}

/// From the board's coordinates, whose y goes down, to those of the file, whose y goes up.
fn from(origin: Point, at: Point) -> Point {
    Point::new(at.x - origin.x, origin.y - at.y)
}

/// Tenths of a thousandth of an inch, kept within `limit` either way.
fn decimils(length: Nm, limit: i64) -> i64 {
    ((length as f64 / 2540.0).round() as i64).clamp(-limit, limit)
}

/// The names of nets as the file has room for them, each kept by one net alone.
#[derive(Default)]
struct Names {
    of_net: HashMap<NetId, String>,
    taken: HashSet<String>,
}

impl Names {
    fn of(&mut self, board: &Board, net: NetId) -> String {
        let name = board.nets.get(net.0 as usize).map_or("", |n| &n.name);
        if name.is_empty() {
            return NO_NET.to_owned();
        }
        if let Some(known) = self.of_net.get(&net) {
            return known.clone();
        }
        let plain: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_graphic() {
                    c.to_ascii_uppercase()
                } else {
                    '?'
                }
            })
            .collect();
        // The end of a name says more than its start, which is often the same sheet.
        let tail = plain[plain.len().saturating_sub(NAME_ROOM)..].to_owned();
        let mut unique = tail.clone();
        let mut number = 0;
        while !self.taken.insert(unique.clone()) {
            number += 1;
            // The end of the name with a number after it, as KiCad makes them.
            unique = format!("{}#{number}", &tail[tail.len().saturating_sub(10)..]);
        }
        self.of_net.insert(net, unique.clone());
        unique
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_rounded_and_kept_in_their_columns() {
        assert_eq!(decimils(2540 * 5 + 1270, 9999), 6);
        assert_eq!(decimils(-2540 * 5 - 1270, 9999), -6);
        assert_eq!(decimils(1_000_000_000, 9999), 9999);
    }

    #[test]
    fn names_that_meet_once_cut_short_are_told_apart() {
        let net = |name: &str| ecad_model::Net {
            name: name.into(),
            class: 0,
        };
        let board = Board {
            nets: vec![
                net(""),
                net("/a/SPI_HELPER_CS_N"),
                net("/b/SPI_HELPER_CS_N"),
                net("vcc"),
            ]
            .into(),
            ..Board::default()
        };
        let mut names = Names::default();
        let named: Vec<String> = (0..4).map(|n| names.of(&board, NetId(n))).collect();
        assert_eq!(named, ["N/C", "PI_HELPER_CS_N", "ELPER_CS_N#1", "VCC"]);
        assert_eq!(names.of(&board, NetId(2)), "ELPER_CS_N#1", "a net keeps its name");
    }

    #[test]
    fn pads_are_reached_from_the_side_their_copper_is_on() {
        let copper: Vec<LayerId> = (0..4).map(LayerId).collect();
        let set = |ids: &[u8]| ids.iter().map(|&i| LayerId(i)).collect::<LayerSet>();
        assert_eq!(access(&copper, set(&[0, 1, 2, 3])), Some(0));
        assert_eq!(access(&copper, set(&[0])), Some(1));
        assert_eq!(access(&copper, set(&[3])), Some(4));
        assert_eq!(access(&copper, set(&[2])), Some(3));
        assert_eq!(access(&copper, set(&[10])), None);
    }

    #[test]
    fn mask_covers_a_via_as_it_says_itself_then_as_the_board_does() {
        let via = |top| ecad_model::Via {
            cover: ecad_model::Cover {
                tented: [top, None],
                ..Default::default()
            },
            ..Default::default()
        };
        let mut board = Board {
            vias: vec![via(Some(false)), via(None)].into(),
            ..Board::default()
        };
        let program = crate::Program {
            vendor: String::new(),
            name: String::new(),
            version: String::new(),
        };
        let mut options = Options::new("board", program);
        let masks = |board: &Board, options: &Options| vias(board, options).iter().map(|v| v.mask).collect::<Vec<u8>>();
        assert_eq!(masks(&board, &options), [2, 3]);
        board.cover.tented = [None, Some(false)];
        assert_eq!(masks(&board, &options), [0, 1]);
        options.tented = Some(true);
        assert_eq!(masks(&board, &options), [3, 3]);
    }
}
