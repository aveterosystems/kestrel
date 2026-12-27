//! Which family a footprint is, which sizes it has, and where the package sits over its pads.
//! Names give the family and the sizes; what they leave out comes from the standard, and then from the pads.
//! The pads give where it sits, which way it lies, and where each lead lands.

use std::sync::Arc;

use ecad_model::{Footprint, Layer, PadKind, mm};

use super::{
    Family, Fit, Form, Generic, Sizes, Source, Terminal,
    drawing::Drawing,
    heights::height,
    names::{Named, read, stem},
    pads::{Pad, outline, pads},
    solid::colour,
    standard::{Standard, standard},
    turn::Turn,
};

/// Lays out a package for a footprint, from its names first and its pads after.
pub(super) fn lay_out(footprint: &Footprint, layers: &[Layer], names: &[&str]) -> Option<Generic> {
    let pads = pads(footprint);
    let read: Vec<(&str, Named)> = names.iter().filter_map(|n| Some((*n, read(n)?))).collect();
    let named = read.iter().find(|(_, n)| n.family.is_some());
    let family = named.and_then(|(_, n)| n.family).or_else(|| from_pads(footprint))?;
    if pads.is_empty() {
        return None;
    }
    // Model names come first, as EasyEDA's give the height and footprint names do not.
    let merged = merge(read.iter().skip(1).chain(read.first()).map(|(_, n)| n), family);
    let standard = standard(family, &merged.kind);
    let (turned, middle) = place(family, &pads);
    let turn = Turn::quarter(turned);
    // Where no name gives a size, the body is as it is drawn.
    let sized = family != Family::UsbC && merged.length.or(merged.diameter).or(standard.length).is_some();
    let body = outline(footprint, layers, false);
    let centre = body
        .as_ref()
        .filter(|_| !sized)
        .map_or(middle, |b| [0, 1].map(|i| (b.min[i] + b.max[i]) / 2.0));
    let terminals = pads.iter().map(|p| terminal(p, turn, centre)).collect();
    let source = source(&read, named.map(|(name, _)| *name), &standard);
    let mut generic = Generic {
        family,
        sizes: Sizes {
            leads: 0,
            pitch: None,
            length: 0,
            width: 0,
            height: 0,
            span: None,
        },
        source,
        fit: Fit::default(),
        terminals,
        holes: vec![],
        turn,
        centre,
        light: merged.light.map(light),
        form: Form::Flat,
        drawing: Drawing::default(),
        name: names
            .iter()
            .map(|n| stem(n).to_uppercase())
            .collect::<Vec<_>>()
            .join(" "),
        housing: colour::BODY,
    };
    generic.sizes = sizes(&generic, &merged, &standard);
    let Some(body) = body else { return Some(generic) };
    let mut sides = turn.back([0, 1].map(|i| body.max[i] - body.min[i])).map(f64::abs);
    if family.leads_across() || family == Family::UsbC {
        sides.reverse();
    }
    if sized {
        // Some names give the shorter side first, which the drawing shows.
        let [length, width, _] = generic.mm();
        let off = |a: f64, b: f64| (a - sides[0]).abs() + (b - sides[1]).abs();
        if off(width, length) + 0.5 < off(length, width) {
            (generic.sizes.length, generic.sizes.width) = (generic.sizes.width, generic.sizes.length);
        }
        return Some(generic);
    }
    [generic.sizes.length, generic.sizes.width] = sides.map(|v| mm(v.max(0.2)));
    let stems: Vec<String> = names.iter().map(|n| stem(n).to_uppercase()).collect();
    let description = footprint.description.as_deref().unwrap_or("").to_uppercase();
    let (high, from) = height(&generic, &stems, &description);
    generic.sizes.height = mm(high);
    generic.source = Source::Outline(from);
    Some(generic)
}

/// A name says nothing, but two equal pads for surface mounting make a chip part.
fn from_pads(footprint: &Footprint) -> Option<Family> {
    let [a, b] = &footprint.pads[..] else { return None };
    let chip = a.kind == PadKind::Smd && b.kind == PadKind::Smd && a.size == b.size;
    chip.then_some(Family::ChipResistor)
}

/// One reading from all names: each size from the first name that gives it.
fn merge<'a>(all: impl Iterator<Item = &'a Named>, family: Family) -> Named {
    let mut out = Named {
        family: Some(family),
        ..Default::default()
    };
    for n in all.filter(|n| n.family.is_none_or(|f| f == family)) {
        if out.kind.is_empty() {
            out.kind.clone_from(&n.kind);
        }
        out.leads = out.leads.or(n.leads);
        out.pitch = out.pitch.or(n.pitch);
        out.length = out.length.or(n.length);
        out.width = out.width.or(n.width);
        out.height = out.height.or(n.height);
        out.span = out.span.or(n.span);
        out.diameter = out.diameter.or(n.diameter);
        out.grid = out.grid.or(n.grid);
        out.light = out.light.or(n.light);
    }
    out
}

/// Where the sizes came from: the name that gave the body, the standard, or the pads.
fn source(read: &[(&str, Named)], named: Option<&str>, standard: &Standard) -> Source {
    let gave = |n: &Named| n.length.is_some() || n.diameter.is_some();
    if let Some((name, _)) = read.iter().skip(1).chain(read.first()).find(|(_, n)| gave(n)) {
        return Source::Name(Arc::from(*name));
    }
    match named {
        Some(name) if standard.length.is_some() => Source::Standard(Arc::from(name)),
        _ => Source::Pads,
    }
}

/// Which way the package lies and where its middle is, from the pads. The package's x is where a part with two
/// ends has them, or where the leads of a part with rows point.
pub(super) fn place(family: Family, pads: &[Pad]) -> (bool, [f64; 2]) {
    let first = pads[0].at;
    let (min, max) = pads.iter().fold((first, first), |(min, max), p| {
        (
            [min[0].min(p.at[0]), min[1].min(p.at[1])],
            [max[0].max(p.at[0]), max[1].max(p.at[1])],
        )
    });
    let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    let extent = [max[0] - min[0], max[1] - min[1]];
    let distinct = |axis: usize| {
        let mut all: Vec<i64> = pads.iter().map(|p| (p.at[axis] * 20.0).round() as i64).collect();
        all.sort_unstable();
        all.dedup();
        all.len()
    };
    let turned = match family {
        Family::Sot | Family::Soic | Family::Ssop | Family::Qfn => distinct(0) > distinct(1),
        Family::UsbC => {
            let surface: Vec<Pad> = pads.iter().filter(|p| !p.hole).cloned().collect();
            !surface.is_empty() && extent_of(&surface)[1] > extent_of(&surface)[0]
        }
        _ if ends(family) => extent[1] > extent[0],
        _ => extent[0] > extent[1] + 0.01,
    };
    (turned, centre)
}

/// Families whose length runs from one end to the other, along the package's x.
pub(super) fn ends(family: Family) -> bool {
    matches!(
        family,
        Family::ChipResistor
            | Family::ChipCapacitor
            | Family::ChipInductor
            | Family::ChipFuse
            | Family::ChipLed
            | Family::PowerInductor
            | Family::SodDiode
            | Family::MouldedDiode
            | Family::Crystal
            | Family::Electrolytic
            | Family::ThroughHoleLed
    )
}

fn extent_of(pads: &[Pad]) -> [f64; 2] {
    let along = |axis: usize| {
        let values = pads.iter().map(|p| p.at[axis]);
        values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
    };
    [along(0), along(1)]
}

/// A pad as the package sees it.
pub(super) fn terminal(pad: &Pad, turn: Turn, centre: [f64; 2]) -> Terminal {
    Terminal {
        number: pad.number.clone(),
        at: turn.back([pad.at[0] - centre[0], pad.at[1] - centre[1]]),
        half: turn.back(pad.half).map(f64::abs),
        hole: pad.hole,
    }
}

/// The sizes: what the names say, then the standard, then what the pads show.
fn sizes(generic: &Generic, named: &Named, standard: &Standard) -> Sizes {
    let shown = Shown::new(generic);
    let leads = named.grid.map(|[r, c]| r * c);
    let leads = named.leads.or(leads).or(standard.leads).unwrap_or(shown.count);
    let pitch = named.pitch.or(standard.pitch).or(shown.pitch);
    let (mut length, mut width) = match (named.diameter, generic.family) {
        (Some(d), Family::Electrolytic | Family::ThroughHoleLed) => (d, d),
        _ => (
            named.length.or(standard.length).unwrap_or(shown.size[0]),
            named.width.or(standard.width).unwrap_or(shown.size[1]),
        ),
    };
    // Some names give the side along the leads first, which the pads show.
    let off = |a: f64, b: f64| (a - shown.size[0]).abs() + (b - shown.size[1]).abs();
    if generic.family.leads_across() && off(width, length) + 0.5 < off(length, width) {
        (length, width) = (width, length);
    }
    let rows = matches!(generic.family, Family::Sot | Family::Soic | Family::Ssop | Family::Qfp);
    // The standard's span goes with the standard's width; a wider body has its own.
    let usual = standard.span.filter(|s| *s > width + 0.3);
    let span = named.span.or(usual).or(rows.then_some(shown.span));
    Sizes {
        leads,
        pitch: pitch.filter(|p| *p > 0.0).map(mm),
        length: mm(length.max(0.2)),
        width: mm(width.max(0.2)),
        height: mm(named.height.unwrap_or(standard.height).max(0.1)),
        span: span.map(mm),
    }
}

/// What the pads show of a package's sizes.
pub(super) struct Shown {
    count: usize,
    pub pitch: Option<f64>,
    /// Length and width of a body that would sit over them.
    size: [f64; 2],
    /// From the outer end of one row of pads to the other, short of their full length.
    pub span: f64,
}

impl Shown {
    pub fn new(generic: &Generic) -> Self {
        let terminals = &generic.terminals;
        let mut numbers: Vec<&str> = terminals.iter().map(|t| &*t.number).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let mut pitch: Option<f64> = None;
        for (i, a) in terminals.iter().enumerate() {
            for b in &terminals[i + 1..] {
                let d = (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]);
                if d > 0.05 {
                    pitch = Some(pitch.map_or(d, |p| p.min(d)));
                }
            }
        }
        let reach = |axis: usize| {
            terminals
                .iter()
                .map(|t| t.at[axis].abs() + t.half[axis])
                .fold(0.0, f64::max)
        };
        let middle = |axis: usize| terminals.iter().map(|t| t.at[axis].abs()).fold(0.0, f64::max);
        // Of the outer pads, as the one under the middle can be larger.
        let outer = terminals.iter().filter(|t| t.at[0].abs() > middle(0) - 0.6);
        let pad_long = outer.map(|t| t.half[0]).fold(0.0, f64::max);
        let rows_long = 2.0 * middle(1) + pitch.unwrap_or(0.0);
        // shortcut: bodies are guessed from how far pads reach, by family; good to a few tenths of a millimetre
        let size = match generic.family {
            f if ends(f) => [2.0 * middle(0), 2.0 * reach(1) * 0.8],
            Family::Qfn => [
                rows_long.max(2.0 * middle(1) + 0.3 * pad_long),
                2.0 * middle(0) + 0.3 * pad_long,
            ],
            Family::Bga => [rows_long, 2.0 * middle(0) + pitch.unwrap_or(0.0)],
            Family::Qfp => [2.0 * middle(1) - 1.1 * pad_long, 2.0 * middle(0) - 1.1 * pad_long],
            Family::Sot | Family::Soic | Family::Ssop => [rows_long, 2.0 * middle(0) - 1.1 * pad_long],
            Family::PinHeader | Family::Socket => [2.0 * middle(1) + 2.54, 2.0 * middle(0) + 2.54],
            // The legs of a tactile switch leave its long sides, and stand a little in from its ends.
            Family::TactileSwitch => [
                (2.0 * middle(1) - 0.5).clamp(3.0, 12.0),
                (2.0 * middle(0) + 1.5).clamp(3.0, 12.0),
            ],
            _ => [2.0 * reach(1), 2.0 * reach(0)],
        };
        Self {
            count: numbers.len(),
            pitch,
            size,
            span: 2.0 * middle(0) + pad_long,
        }
    }
}

/// A LED's colour by its name, as see-through plastic.
fn light(name: &str) -> ecad_step::Colour {
    match name {
        "RED" => [0.878, 0.271, 0.227, 0.8],
        "GREEN" => [0.3, 0.8, 0.4, 0.8],
        "YELLOW" | "AMBER" | "ORANGE" => [0.95, 0.7, 0.2, 0.8],
        "WHITE" => [0.92, 0.93, 0.95, 0.7],
        _ => [0.302, 0.561, 0.91, 0.78],
    }
}
