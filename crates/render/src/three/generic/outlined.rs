//! Parts whose names give no sizes, such as relays, transformers, fuses and most connectors. The name gives the family, the outline on the fabrication layer the body, and the pads where the pins are.

use std::sync::Arc;

use ecad_model::{Footprint, Layer, mm};

use super::{
    Family, Fit, Form, Generic, Sizes, Source,
    drawing::Drawing,
    heights::{Height, height, long},
    kinds::KINDS,
    layout::{Shown, place, terminal},
    names::{read, stem},
    pads::{Outline, Pad, holes, nose, outline, overhang, pads},
    solid::colour,
    turn::Turn,
};

/// Lays out such a part. `None` for every other part, and where neither an outline nor a name says how large it is.
pub(super) fn lay_out(footprint: &Footprint, layers: &[Layer], names: &[&str]) -> Option<Generic> {
    let description = footprint.description.as_deref().unwrap_or("").to_uppercase();
    let known = names
        .iter()
        .find_map(|name| Some((family(name, &description, footprint)?, colour::BODY)));
    let (family, housing) = known.or_else(|| names.iter().find_map(|name| kind(name)))?;
    let mut pads = pads(footprint);
    drop_vias(&mut pads);
    // A shaft is a second rectangle beside the body, but of one that stands only the leads are drawn there.
    let stands = names.iter().any(|n| n.to_uppercase().contains("VERTICAL"));
    let whole = family == Family::TabPackage || (family.has_nose() && !stands);
    let (body, named) = match outline(footprint, layers, whole) {
        Some(body) => (body, None),
        None => named_body(names, &pads)?,
    };
    let family = by_leads(family, &pads, &body, names);
    let size = [0, 1].map(|i| body.max[i] - body.min[i]);
    if size[0].min(size[1]) < 0.15 {
        return None;
    }
    let stems: Vec<String> = names.iter().map(|n| stem(n).to_uppercase()).collect();
    let centre = [0, 1].map(|i| (body.min[i] + body.max[i]) / 2.0);
    let name = stems.join(" ");
    let nose = (family == Family::AudioJack || family.has_nose())
        .then(|| nose(footprint, layers, &body))
        .flatten();
    let upright = match family {
        // Their names do not say it, but a nose is only drawn where it lies.
        Family::PressureSensor => nose.is_none(),
        Family::VibrationMotor | Family::AudioPlug => false,
        // These stand unless they are said to lie, or are soldered to pads.
        Family::TabPackage | Family::SmallTransistor => !name.contains("HORIZONTAL") && !flat(&name, &pads),
        // These have no other form, whatever a name calls it.
        Family::SocketStrip | Family::BoardToBoard | Family::SpringContacts => true,
        Family::BananaSocket if name.contains("BANANA_JACK") => true,
        family if family.has_nose() => {
            let sideways = ["HORIZONTAL", "ANGLED", "GW12LXH", "SAQN", "MSK12C02"];
            !sideways.iter().any(|word| name.contains(word))
        }
        Family::EdgeSocket if name.contains("-DV") => true,
        // A ring that lies is as long as it is wide.
        Family::Toroid if name.contains("HORIZONTAL") || name.contains("L_COMMONMODE_VAC") => false,
        Family::Toroid if size[0].max(size[1]) > size[0].min(size[1]) * 1.3 => true,
        _ => name.contains("VERTICAL") || name.contains("STRAIGHT"),
    };
    let over = nose.or_else(|| overhang(footprint, layers, &body));
    let turn = match family {
        // KiCad draws terminal blocks with the wires coming from below, so those are never turned.
        Family::TerminalBlock | Family::SolderWire => Turn(0),
        // One that stands has its back at the top as drawn, and its leads can be too near its middle to tell.
        Family::TabPackage if upright && size[0] > size[1] => Turn(2),
        _ if (family.at_the_edge() || family.has_nose()) && !upright && over.is_some() => {
            Turn::facing(over.unwrap_or([0, -1]))
        }
        _ if family.has_front() => way(family, &pads, centre, size, upright),
        _ if family.leads_across() => Turn::quarter(place(family, &pads).0),
        _ => Turn::quarter(size[1] > size[0] + 0.01),
    };
    let mut sides = turn.back(size).map(f64::abs);
    if family.leads_across() {
        sides.reverse();
    }
    let [length, width] = sides;
    let mut numbers: Vec<&str> = pads.iter().map(|p| &*p.number).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let axial = matches!(family, Family::AxialDiode | Family::AxialInductor);
    let mut generic = Generic {
        family,
        sizes: Sizes {
            leads: numbers.len(),
            pitch: None,
            length: mm(length),
            width: mm(width),
            height: 0,
            span: None,
        },
        source: Source::Outline(Height::Usual),
        fit: Fit::default(),
        terminals: pads.iter().map(|p| terminal(p, turn, centre)).collect(),
        holes: holes(footprint)
            .map(|at| turn.back([at[0] - centre[0], at[1] - centre[1]]))
            .collect(),
        turn,
        centre,
        light: None,
        form: match (body.round && !family.has_front() && !(axial && upright), upright) {
            (true, _) => Form::Round,
            (_, true) => Form::Upright,
            _ => Form::Flat,
        },
        name,
        drawing: Drawing::new(footprint, layers, turn, centre),
        housing,
    };
    if family.leads_across() || family == Family::SodDiode {
        let shown = Shown::new(&generic);
        generic.sizes.pitch = shown.pitch.map(mm);
        generic.sizes.span = Some(mm(shown.span));
    }
    if axial
        && !upright
        && let Some(long) = long(&description)
    {
        // The box around one that lies has its leads too.
        generic.sizes.length = mm(long.min(length));
    }
    let (high, from) = height(&generic, &stems, &description);
    generic.sizes.height = mm(high);
    generic.source = named.map_or(Source::Outline(from), Source::Name);
    Some(generic)
}

/// Whether a transistor package lies on its tab: with pads for surface mounting, or a name that says where its tab is.
fn flat(name: &str, pads: &[Pad]) -> bool {
    name.contains("_TAB") || !pads.iter().any(|p| p.hole)
}

/// Drops the vias that cool a part: small holes, and holes inside a larger pad of the same number.
fn drop_vias(pads: &mut Vec<Pad>) {
    let all = pads.clone();
    let inside = |p: &Pad, o: &Pad| {
        let larger = o.half[0] * o.half[1] > p.half[0] * p.half[1] * 1.5;
        larger && o.number == p.number && (0..2).all(|i| (p.at[i] - o.at[i]).abs() < o.half[i])
    };
    pads.retain(|p| !p.hole || !all.iter().any(|o| inside(p, o)));
}

/// Which package it is of those a library holds side by side: one in a socket, one whose pads lie beyond its body,
/// for leads, or one whose pads are under its edge.
fn by_leads(family: Family, pads: &[Pad], body: &Outline, names: &[&str]) -> Family {
    let says = |word: &str| names.iter().any(|n| stem(n).to_uppercase().contains(word));
    let outside = |p: &&Pad| (0..2).any(|i| p.at[i] < body.min[i] - 0.06 || p.at[i] > body.max[i] + 0.06);
    match family {
        Family::Dip | Family::JLeaded if says("SOCKET") => Family::IcSocket,
        Family::Soic | Family::Sot if pads.iter().filter(outside).count() * 2 < pads.len() => Family::Qfn,
        Family::Bga if says("LFCSP") => Family::Qfn,
        family => family,
    }
}

/// How a connector lies. One that opens to the side has its front, negative y, away from the pads of its contacts, as
/// those are at the back; an upright one has its contacts along x and leans back over them.
fn way(family: Family, pads: &[Pad], centre: [f64; 2], size: [f64; 2], upright: bool) -> Turn {
    let numbered = |p: &&Pad| p.number.bytes().all(|b| b.is_ascii_digit());
    let contacts: Vec<[f64; 2]> = match pads.iter().filter(numbered).map(|p| p.at).collect::<Vec<_>>() {
        none if none.is_empty() => pads.iter().map(|p| p.at).collect(),
        some => some,
    };
    let middle = |of: &[[f64; 2]], i: usize| of.iter().map(|at| at[i]).sum::<f64>() / of.len().max(1) as f64;
    let off = [0, 1].map(|i| middle(&contacts, i) - centre[i]);
    let reach = [0, 1].map(|i| {
        let along = contacts.iter().map(|at| at[i]);
        along.clone().fold(f64::MIN, f64::max) - along.fold(f64::MAX, f64::min)
    });
    let steps = [0, 1].map(|i| step(&contacts, i));
    let across = if family.in_long_rows() && (steps[0] - steps[1]).abs() > 0.1 {
        steps[0] < steps[1]
    } else if !upright {
        off[1].abs() / size[1] >= off[0].abs() / size[0]
    } else if (reach[0] - reach[1]).abs() > 0.1 {
        reach[0] > reach[1]
    } else {
        size[0] >= size[1]
    };
    let axis = usize::from(across);
    let mut back = off[axis];
    if back.abs() < 0.05 {
        // Contacts at the front and the back alike leave the pads that hold the body to tell.
        let all: Vec<[f64; 2]> = pads.iter().map(|p| p.at).collect();
        back = middle(&all, axis) - centre[axis];
    }
    match across {
        true if back < -0.01 => Turn(2),
        true => Turn(0),
        false if back > 0.01 => Turn(3),
        false => Turn(1),
    }
}

/// The least step from one contact to the next along an axis, which is their pitch where they stand in a row.
fn step(contacts: &[[f64; 2]], axis: usize) -> f64 {
    let mut at: Vec<f64> = contacts.iter().map(|at| at[axis]).collect();
    at.sort_by(f64::total_cmp);
    let steps = at.windows(2).map(|p| p[1] - p[0]).filter(|s| *s > 0.12);
    steps.fold(f64::MAX, f64::min)
}

/// The family and the colour of a kind that is known by its maker or series, or else by its library.
fn kind(name: &str) -> Option<(Family, ecad_step::Colour)> {
    let known = read(name).is_some_and(|n| n.family.is_some());
    let up = name.to_uppercase();
    let stem = stem(&up);
    let starts = |key: &str| {
        if key.contains(':') {
            !known && up.starts_with(key)
        } else {
            stem.starts_with(key)
        }
    };
    let rows = KINDS.iter().filter(|(key, ..)| starts(key));
    let (_, family, colour) = rows.max_by_key(|(key, ..)| (!key.contains(':'), key.len()))?;
    Some((*family, *colour))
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
