//! Small circuits for the tests, written as lines of text.

use std::sync::Arc;

use ecad_model::{Board, Footprint, Net, NetId, Pad, PinKind, Placement, Point, Property, mm};

use super::Pin;

/// A pin with this name and no net.
pub(crate) fn pin(name: &str) -> Pin {
    Pin {
        number: name.into(),
        name: name.to_owned(),
        kind: PinKind::Unspecified,
        net: NetId::NONE,
        drawn: None,
    }
}

pub(crate) fn pins(names: &[&str]) -> Vec<Pin> {
    names.iter().map(|name| pin(name)).collect()
}

/// A board from lines such as `U1 Regulator:LM7805 7805 | IN=+12V! GND=GND OUT=+5V^`: reference, symbol and value,
/// then each pin as its name and its net. Pins are numbered from 1 and stand 1 mm apart, parts 10 mm. A `!` after the
/// net makes it a power input, `^` a power output and `>` an output.
pub(crate) fn board(lines: &str) -> Board {
    let mut nets = vec![Net::default()];
    let mut footprints = vec![];
    for (row, line) in lines.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
        let (head, tail) = line.split_once('|').expect("a part and its pins");
        let head: Vec<&str> = head.split_whitespace().collect();
        let pads = (0..)
            .zip(tail.split_whitespace())
            .map(|(k, pin)| pad(k, pin, &mut nets));
        let property = |name: &str, value: &str| Property {
            name: name.into(),
            value: value.into(),
            text: None,
        };
        footprints.push(Arc::new(Footprint {
            pads: pads.collect(),
            uuid: format!("id-{}", head[0]).into(),
            library: head[1].into(),
            place: Placement {
                at: Point::new(0, mm(10.0) * row as i64),
                angle: 0.0,
            },
            properties: vec![
                property("Reference", head[0]),
                property("Value", head.get(2).unwrap_or(&"")),
            ],
            ..Footprint::default()
        }));
    }
    Board {
        nets: Arc::new(nets),
        footprints: Arc::new(footprints),
        ..Board::default()
    }
}

fn pad(at: i64, text: &str, nets: &mut Vec<Net>) -> Pad {
    let (name, net) = text.split_once('=').expect("a pin and its net");
    let (net, kind) = match net.as_bytes().last() {
        Some(b'!') => (&net[..net.len() - 1], "power_in"),
        Some(b'^') => (&net[..net.len() - 1], "power_out"),
        Some(b'>') => (&net[..net.len() - 1], "output"),
        _ => (net, "passive"),
    };
    let known = nets.iter().position(|n| *n.name == *net);
    let place = known.unwrap_or_else(|| {
        nets.push(Net {
            name: net.into(),
            ..Net::default()
        });
        nets.len() - 1
    });
    Pad {
        number: (at + 1).to_string().into(),
        at: Point::new(mm(1.0) * at, 0),
        size: (mm(0.5), mm(0.5)),
        net: NetId(place as u32),
        function: Some(name.into()),
        pin_type: kind.into(),
        ..Pad::default()
    }
}
