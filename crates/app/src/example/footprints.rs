//! The parts of the example on its board.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::*;

use crate::example::{board::NetList, parts::PARTS};

/// Where the pads of each net are, in millimetres.
pub(super) type PadsOfNets = BTreeMap<NetId, Vec<(f64, f64)>>;

pub(crate) fn footprints(nets: &mut NetList) -> (Vec<Arc<Footprint>>, PadsOfNets) {
    let mut places = PadsOfNets::new();
    let made = PARTS.iter().map(|&(reference, value, library, about, _, at, pins)| {
        let pins: Vec<&str> = pins.split(' ').collect();
        let pads = pins.iter().enumerate().map(|(i, pin)| {
            let (function, net) = pin.split_once('=').unwrap_or((pin, ""));
            let net = nets.number(net);
            let (spot, size) = pad_place(library, i, pins.len());
            if net != NetId::NONE {
                places.entry(net).or_default().push((at.0 + spot.0, at.1 + spot.1));
            }
            pad(i + 1, function, net, spot, size, library.contains("Castellated"))
        });
        let pads = pads.collect();
        let about = if about.is_empty() { plain(reference) } else { about };
        Arc::new(footprint(reference, value, library, about, at, pads))
    });
    (made.collect(), places)
}

fn footprint(reference: &str, value: &str, library: &str, about: &str, at: (f64, f64), pads: Vec<Pad>) -> Footprint {
    let property = |name: &str, value: &str| Property {
        name: name.into(),
        value: value.into(),
        text: None,
    };
    Footprint {
        library: library.into(),
        uuid: reference.into(),
        place: Placement {
            at: Point::mm(at.0, at.1),
            angle: 0.,
        },
        side: Side::Top,
        locked: reference.starts_with('J'),
        properties: vec![property("Reference", reference), property("Value", value)],
        description: Some(about.into()),
        path: None,
        flags: FootprintFlags {
            smd: true,
            ..Default::default()
        },
        pads,
        shapes: vec![],
        texts: vec![],
        zones: vec![],
        models: vec![],
        net_ties: vec![],
        clearance: None,
        pad_join: None,
        template: None,
        src: None,
    }
}

fn plain(reference: &str) -> &'static str {
    match reference.as_bytes()[0] {
        b'C' => "Ceramic capacitor",
        b'R' => "Resistor, 1%",
        _ => "",
    }
}

/// Where a pad sits: in a row for headers, side by side for small parts, else round a chip.
fn pad_place(library: &str, i: usize, count: usize) -> ((f64, f64), (f64, f64)) {
    if library.contains("Castellated") {
        return (((i as f64 - (count as f64 - 1.) / 2.) * 2.54, 0.), (1.7, 2.6));
    }
    if library.contains("USB_C") {
        return ((2.6, (i as f64 - (count as f64 - 1.) / 2.) * 0.5), (1.1, 0.3));
    }
    if count == 2 {
        let half = if library.contains("0402") { 0.48 } else { 0.8 };
        let size = if library.contains("0402") {
            (0.56, 0.62)
        } else {
            (0.8, 0.95)
        };
        return ((if i == 0 { -half } else { half }, 0.), size);
    }
    // The odd pad out in a flat package is the one under the chip.
    if library.contains("QFN") && i + 1 == count && count % 2 == 1 {
        return ((0., 0.), (3.5, 3.5));
    }
    let count = count.next_multiple_of(4);
    let side = count / 4;
    let along = (i % side) as f64 - (side as f64 - 1.) / 2.;
    let pitch = if count > 24 { 0.5 } else { 0.65 };
    let out = side as f64 * pitch / 2. + 0.55;
    match i / side {
        0 => ((-out, along * pitch), (0.8, 0.28)),
        1 => ((along * pitch, out), (0.28, 0.8)),
        2 => ((out, -along * pitch), (0.8, 0.28)),
        _ => ((-along * pitch, -out), (0.28, 0.8)),
    }
}

fn pad(number: usize, function: &str, net: NetId, at: (f64, f64), size: (f64, f64), hole: bool) -> Pad {
    Pad {
        number: number.to_string().into(),
        kind: if hole { PadKind::Through } else { PadKind::Smd },
        shape: PadShape::RoundRect { ratio: 0.2 },
        at: Point::mm(at.0, at.1),
        angle: 0.,
        size: (mm(size.0), mm(size.1)),
        offset: Point::ZERO,
        drill: hole.then(|| (mm(1.), mm(1.))),
        layers: if hole {
            (0..8).map(LayerId).collect()
        } else {
            [LayerId(0)].into_iter().collect()
        },
        net,
        function: Some(function.into()),
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: Default::default(),
        src: None,
    }
}
