//! The parts and nets: packages and nets in the EDA data, where each part sits in the component layers, and the
//! netlist of points a tester probes.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use ecad_model::{Board, Footprint, NetId, Pad, PadKind, Point, Side};

use super::features::mm;

/// Which package each part has, and where each net's copper is.
pub(super) struct Parts<'a> {
    board: &'a Board,
    /// By the place of each part in the board's list.
    packages: Vec<usize>,
    /// One part of each package, which it is drawn from.
    drawn_from: Vec<&'a Footprint>,
    /// The nets with a name, by their number in the file.
    nets: Vec<NetId>,
    /// The parts and pins on each net, by their places.
    pins: HashMap<NetId, Vec<(usize, usize)>>,
    /// Features of each net, as copper layer and place in it.
    pub wiring: HashMap<NetId, Vec<(usize, usize)>>,
}

impl<'a> Parts<'a> {
    pub(super) fn new(board: &'a Board) -> Self {
        let mut seen: HashMap<(&str, Side, Vec<&str>), usize> = HashMap::new();
        let (mut packages, mut drawn_from) = (vec![], vec![]);
        for part in board.footprints.iter() {
            let key = (
                &*part.library,
                part.side,
                part.pads.iter().map(|p| &*p.number).collect(),
            );
            let next = drawn_from.len();
            let package = *seen.entry(key).or_insert(next);
            if package == next {
                drawn_from.push(&**part);
            }
            packages.push(package);
        }
        let has_name = |(i, net): (usize, &ecad_model::Net)| (!net.name.is_empty()).then_some(NetId(i as u32));
        let mut pins: HashMap<NetId, Vec<(usize, usize)>> = HashMap::new();
        for (i, part) in board.footprints.iter().enumerate() {
            for (pin, pad) in part.pads.iter().enumerate() {
                pins.entry(pad.net).or_default().push((i, pin));
            }
        }
        Self {
            pins,
            board,
            packages,
            drawn_from,
            nets: board.nets.iter().enumerate().filter_map(has_name).collect(),
            wiring: HashMap::new(),
        }
    }

    /// The EDA data: the copper layers, packages with their pins, and nets with the pins and copper they join.
    pub(super) fn eda_data(&self, copper_layers: &[String], program: &str) -> String {
        let mut out = format!("HDR {program}\nUNITS=MM\nLYR {}\n#\n", copper_layers.join(" "));
        for (i, part) in self.drawn_from.iter().enumerate() {
            package(&mut out, i, part);
        }
        for (number, net) in self.nets.iter().enumerate() {
            let _ = writeln!(
                out,
                "# NET {number}\nNET {}",
                self.board.nets[net.0 as usize].name.replace(' ', "_")
            );
            for &(part, pin) in self.pins.get(net).map_or(&[][..], Vec::as_slice) {
                let side = if self.board.footprints[part].side == Side::Bottom {
                    'B'
                } else {
                    'T'
                };
                let _ = writeln!(out, "SNT TOP {side} {part} {pin}");
            }
            if let Some(features) = self.wiring.get(net) {
                out.push_str("SNT TRC\n");
                for (layer, feature) in features {
                    let _ = writeln!(out, "FID C {layer} {feature}");
                }
            }
        }
        out
    }

    /// The parts on one side, with where each pin is and its net.
    pub(super) fn components(&self, side: Side, origin: Point) -> String {
        let mut out = String::from("UNITS=MM\n");
        // A part without pads has nothing to place or test, so ODB++ leaves it out as KiCad does.
        let placed = |(_, p): &(usize, &std::sync::Arc<ecad_model::Footprint>)| p.side == side && !p.pads.is_empty();
        for (i, part) in self.board.footprints.iter().enumerate().filter(placed) {
            let at = place(part.place.at, origin);
            let reference = legal(part.reference());
            let kind = legal(&part.library.replace(':', "_"));
            let _ = writeln!(
                out,
                "# CMP {i}\nCMP {} {at} {} N {reference} {kind}\nPRP Value '{}'",
                self.packages[i],
                clockwise(part.place.angle),
                part.value().replace('\'', "")
            );
            for (pin, pad) in part.pads.iter().enumerate() {
                let (net, subnet) = self.net_of(i, pin, pad);
                let at = place(part.place.apply(pad.at), origin);
                let _ = writeln!(
                    out,
                    "TOP {pin} {at} {} N {net} {subnet} {}",
                    clockwise(pad.angle),
                    legal(&pad.number)
                );
            }
        }
        out
    }

    /// The points a tester probes: every pad and via with its net, and its size.
    pub(super) fn netlist(&self, origin: Point) -> String {
        let mut out = String::from("H optimize n staggered n\n");
        let number = |net: NetId| self.nets.iter().position(|n| *n == net).map_or(0, |n| n + 1);
        out.push_str("$0 $NONE$\n");
        for (i, net) in self.nets.iter().enumerate() {
            let _ = writeln!(
                out,
                "${} {}",
                i + 1,
                self.board.nets[net.0 as usize].name.replace(' ', "_")
            );
        }
        out.push_str("#\n#Netlist points\n#\n");
        for part in self.board.footprints.iter() {
            for pad in &part.pads {
                let width = pad.drill.map_or(pad.size.0.min(pad.size.1), |(w, h)| w.min(h));
                let side = match (pad.drill.is_some(), part.side) {
                    (true, _) => 'B',
                    (false, Side::Bottom) => 'D',
                    (false, _) => 'T',
                };
                let at = place(part.place.apply(pad.at), origin);
                let _ = writeln!(out, "{} {} {at} {side} e e staggered 0 0 0", number(pad.net), mm(width));
            }
        }
        for via in self.board.vias.iter() {
            let at = place(via.at, origin);
            let _ = writeln!(out, "{} {} {at} B e e staggered 0 0 0", number(via.net), mm(via.drill));
        }
        out
    }

    /// The number of a pad's net and of its subnet, which is its place among the pins of the net.
    fn net_of(&self, part: usize, pin: usize, pad: &Pad) -> (i64, i64) {
        let Some(number) = self.nets.iter().position(|n| *n == pad.net) else {
            return (-1, -1);
        };
        let pins = self.pins.get(&pad.net).map_or(&[][..], Vec::as_slice);
        let subnet = pins.iter().position(|&p| p == (part, pin)).unwrap_or_default();
        (number as i64, subnet as i64)
    }
}

/// One package: the box around its pads as its outline, and each pin with its box.
fn package(out: &mut String, index: usize, part: &Footprint) {
    let boxes: BTreeMap<usize, (Point, Point)> = part.pads.iter().enumerate().map(|(i, p)| (i, pad_box(p))).collect();
    let min = boxes.values().fold(Point::new(i64::MAX, i64::MAX), |m, b| {
        Point::new(m.x.min(b.0.x), m.y.min(b.0.y))
    });
    let max = boxes.values().fold(Point::new(i64::MIN, i64::MIN), |m, b| {
        Point::new(m.x.max(b.1.x), m.y.max(b.1.y))
    });
    let (min, max) = if boxes.is_empty() {
        (Point::ZERO, Point::ZERO)
    } else {
        (min, max)
    };
    let pitch = pitch(part);
    let kind = legal(part.library.rsplit(':').next().unwrap_or_default());
    let corner = |p: Point| format!("{} {}", mm(p.x), mm(-p.y));
    let _ = writeln!(
        out,
        "# PKG {index}\nPKG {kind} {} {} {};\n{}",
        mm(pitch),
        corner(Point::new(min.x, max.y)),
        corner(Point::new(max.x, min.y)),
        rect(min, max)
    );
    for (i, pad) in part.pads.iter().enumerate() {
        let (kind, mount, electric) = match pad.kind {
            PadKind::Through => ('T', 'T', 'E'),
            PadKind::Unplated => ('T', 'T', 'M'),
            PadKind::Smd | PadKind::Edge => ('S', 'S', 'E'),
        };
        let name = if pad.number.is_empty() {
            format!("NPTH{i}")
        } else {
            legal(&pad.number)
        };
        let (a, b) = boxes[&i];
        let _ = writeln!(
            out,
            "PIN {name} {kind} {} 0 {electric} {mount}\n{}",
            corner(pad.at),
            rect(a, b)
        );
    }
}

/// The corners of the box around a pad, in the part's own frame.
fn pad_box(pad: &Pad) -> (Point, Point) {
    let half = pad.size.0.max(pad.size.1) / 2;
    (pad.at - Point::new(half, half), pad.at + Point::new(half, half))
}

/// A box as the file draws one: its lower left corner, width and height, with y going up.
fn rect(min: Point, max: Point) -> String {
    format!(
        "RC {} {} {} {}",
        mm(min.x),
        mm(-max.y),
        mm(max.x - min.x),
        mm(max.y - min.y)
    )
}

/// The least distance between two pads, or 0 for a part with fewer than two.
fn pitch(part: &Footprint) -> i64 {
    let mut least = i64::MAX;
    for (i, a) in part.pads.iter().enumerate() {
        for b in &part.pads[i + 1..] {
            least = least.min(a.at.distance(b.at).round() as i64);
        }
    }
    if least == i64::MAX { 0 } else { least }
}

fn place(at: Point, origin: Point) -> String {
    format!("{} {}", mm(at.x - origin.x), mm(origin.y - at.y))
}

/// ODB++ turns clockwise, where the board's angles turn the other way.
fn clockwise(angle: f64) -> String {
    let turned = (360.0 - angle).rem_euclid(360.0);
    let text = format!("{turned:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A name with no spaces, which ODB++ cannot hold in these fields.
fn legal(name: &str) -> String {
    let name = if name.is_empty() { "_" } else { name };
    name.replace([' ', ';'], "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_turn_the_other_way() {
        assert_eq!(clockwise(90.0), "270");
        assert_eq!(clockwise(0.0), "0");
        assert_eq!(clockwise(-45.5), "45.5");
    }

    #[test]
    fn names_lose_their_spaces() {
        assert_eq!(legal("U 1;"), "U_1_");
        assert_eq!(legal(""), "_");
    }
}
