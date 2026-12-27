//! Parts whose names give no sizes: relays, power modules, transformers, buzzers, fuses and terminal blocks. The name
//! gives the family, the outline on the fabrication layer the body, and the pads where the pins are.

use std::sync::Arc;

use ecad_model::{Footprint, Layer, mm};

use super::{
    Family, Fit, Form, Generic, Sizes, Source,
    heights::height,
    layout::terminal,
    names::{read, stem},
    pads::{Outline, Pad, outline, pads},
};

/// Lays out such a part. `None` for every other part, and where neither an outline nor a name says how large it is.
pub(super) fn lay_out(footprint: &Footprint, layers: &[Layer], names: &[&str]) -> Option<Generic> {
    let description = footprint.description.as_deref().unwrap_or("").to_uppercase();
    let family = names.iter().find_map(|name| family(name, &description, footprint))?;
    let mut pads = pads(footprint);
    // Holes this small under a module are vias that cool it, not pins.
    pads.retain(|p| !p.hole || p.half[0].min(p.half[1]) > 0.42);
    let (body, named) = match outline(footprint, layers) {
        Some(body) => (body, None),
        None => named_body(names, &pads)?,
    };
    let size = [0, 1].map(|i| body.max[i] - body.min[i]);
    if size[0].min(size[1]) < 0.5 {
        return None;
    }
    let stems: Vec<String> = names.iter().map(|n| stem(n).to_uppercase()).collect();
    let (high, from) = height(
        family,
        &stems,
        &description,
        size,
        footprint.pads.iter().any(|p| p.drill.is_some()),
    );
    let centre = [0, 1].map(|i| (body.min[i] + body.max[i]) / 2.0);
    // KiCad draws terminal blocks with the wires coming from below, so those are never turned.
    let turned = family != Family::TerminalBlock && size[1] > size[0] + 0.01;
    let [length, width] = if turned { [size[1], size[0]] } else { size };
    let mut numbers: Vec<&str> = pads.iter().map(|p| &*p.number).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let upright = stems.iter().any(|s| s.contains("VERTICAL"));
    Some(Generic {
        family,
        sizes: Sizes {
            leads: numbers.len(),
            pitch: None,
            length: mm(length),
            width: mm(width),
            height: mm(high),
            span: None,
        },
        source: named.map_or(Source::Outline(from), Source::Name),
        fit: Fit::default(),
        terminals: pads.iter().map(|p| terminal(p, turned, centre)).collect(),
        turned,
        centre,
        light: None,
        form: match (body.round, upright) {
            (true, _) => Form::Round,
            (_, true) => Form::Upright,
            _ => Form::Flat,
        },
    })
}

/// The family by the start of a name, in KiCad's and EasyEDA's styles. The library stands in where a name starts with
/// its maker.
fn family(name: &str, description: &str, footprint: &Footprint) -> Option<Family> {
    let up = name.to_uppercase();
    let library = up.split_once(':').map_or("", |(library, _)| library);
    let stem = stem(&up);
    if read(name).is_some_and(|n| n.family.is_some()) {
        return None;
    }
    let says = |words: &[&str]| words.iter().any(|w| stem.contains(w) || description.contains(w));
    let start = |words: &[&str]| words.iter().any(|w| stem.starts_with(w));
    let through = footprint.pads.iter().any(|p| p.drill.is_some());
    let family = match () {
        // A relay's socket is not a relay, and says nothing about the relay in it.
        _ if stem.contains("SOCKET") => return None,
        _ if start(&["RELAY"]) => Family::Relay,
        _ if start(&["CONVERTER_ACDC", "CONVERTER_DCDC", "PWRM-"]) => Family::PowerModule,
        _ if start(&["TRANSFORMER", "AUTOTRANSFORMER"]) || library.starts_with("TRANSFORMER_") => match () {
            _ if stem.contains("TOROID") => Family::Toroid,
            _ if says(&["ENCAPSULATED"]) => Family::Transformer,
            _ if says(&["FLYBACK", "BOBBIN", "ETD29", "WE-AGDT-EP", "_ED8_", "GATE DRIVE"]) => Family::OpenTransformer,
            _ => Family::Transformer,
        },
        _ if start(&["BUZZER", "MAGNETICBUZZER", "BUZ-"]) => Family::Buzzer,
        _ if start(&["GDT"]) => Family::GasTube,
        _ if start(&["FUSEHOLDER"]) => {
            let open = through && !["CYLINDER-", "BLADE", "KEYSTONE_3555"].iter().any(|w| stem.contains(w));
            if open { Family::FuseClips } else { Family::FuseHolder }
        }
        // An electronic fuse is a chip in a flat package, which its name does not describe.
        _ if start(&["FUSE_BOURNS_TBU"]) => return None,
        _ if start(&["FUSE"]) => match () {
            _ if says(&["PTC", "RESETTABLE", "MF-SM"]) => Family::ResettableFuse,
            _ if says(&["BLADE"]) => Family::BladeFuse,
            _ => Family::Fuse,
        },
        _ if start(&["TERMINALBLOCK"]) || library.starts_with("TERMINALBLOCK") => Family::TerminalBlock,
        _ => return None,
    };
    Some(family)
}

/// The body where nothing is drawn, from the sizes in a name, over the middle of the pads. Also that name.
fn named_body(names: &[&str], pads: &[Pad]) -> Option<(Outline, Option<Arc<str>>)> {
    let (name, length, width, round) = names.iter().find_map(|name| {
        let named = read(name)?;
        let sides = named.length.zip(named.width).map(|(l, w)| (*name, l, w, false));
        named.diameter.map(|d| (*name, d, d, true)).or(sides)
    })?;
    let along = |axis: usize| {
        let at = pads.iter().map(|p| p.at[axis]);
        at.clone().reduce(f64::min).zip(at.reduce(f64::max))
    };
    let (x, y) = (along(0)?, along(1)?);
    // The longer side lies along the longer reach of the pads.
    let (long, wide) = (length.max(width), length.min(width));
    let size = if y.1 - y.0 > x.1 - x.0 {
        [wide, long]
    } else {
        [long, wide]
    };
    let centre = [(x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0];
    let body = Outline {
        min: [0, 1].map(|i| centre[i] - size[i] / 2.0),
        max: [0, 1].map(|i| centre[i] + size[i] / 2.0),
        round,
    };
    Some((body, Some(Arc::from(name))))
}
