//! What a body is made of in a few words, for whoever holds it against the drawing.

use ecad_model::{Nm, to_mm};

use super::{Body, Figure, Form, Origin, PinKind, Pins, Row, Shape};
use crate::footprint::Size;

/// One line about a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// Such as "White box".
    pub what: String,
    /// Such as "29 × 12.7 × 15.4 mm".
    pub size: String,
    /// Places among the body's sources, each once.
    pub from: Vec<usize>,
}

impl Body {
    /// Its total, then every solid with its cuts, then the pins.
    pub fn told(&self) -> Vec<Told> {
        let total = self.total.iter().map(|(sizes, from)| Told {
            what: "Total".into(),
            size: format!("{} mm", sizes.map(range).join(" × ")),
            from: vec![*from],
        });
        let solids = self.solids.iter().flat_map(|solid| {
            let first = of(solid.material.name(), &solid.shape, &solid.rows);
            let cuts = solid.cuts.iter().map(|cut| of("cut-out,", &cut.shape, &cut.rows));
            std::iter::once(first).chain(cuts)
        });
        total.chain(solids).chain(self.pins.iter().map(of_pins)).collect()
    }

    /// Why some of its sizes are what they are, where nobody gave them.
    pub fn assumed(&self) -> impl Iterator<Item = &str> {
        self.sources.iter().filter_map(|origin| match origin {
            Origin::Assumed(why) => Some(why.as_str()),
            _ => None,
        })
    }
}

fn of(before: &str, shape: &Shape, rows: &[Row]) -> Told {
    let along = shape.along as usize;
    let form = match &shape.form {
        Form::Box => "box",
        Form::Cylinder => "cylinder",
        Form::Outline(_) => "outline",
    };
    let count: usize = rows.iter().map(|row| row.count).product();
    let times = if count > 1 {
        format!(" × {count}")
    } else {
        String::new()
    };
    let across: Vec<Figure> = (0..3).filter(|i| *i != along).map(|i| shape.size[i]).collect();
    let mut figures = match &shape.form {
        Form::Box => shape.size.to_vec(),
        Form::Cylinder => vec![across[0], shape.size[along]],
        Form::Outline(points) => points.iter().flatten().copied().chain([shape.size[along]]).collect(),
    };
    let size = match &shape.form {
        Form::Box => format!("{} mm", times_of(&figures)),
        Form::Cylinder if across[0].is == across[1].is => format!("⌀ {} mm", times_of(&figures)),
        Form::Cylinder => format!("{} mm", times_of(&shape.size)),
        Form::Outline(points) => format!("{} corners, {} mm long", points.len(), length(shape.size[along].is)),
    };
    let edges = [
        ("chamfer", shape.chamfer),
        ("rounded", shape.round),
        ("corners", shape.corners),
    ];
    let edges = edges.into_iter().filter(|(_, figure)| figure.is != 0);
    let mut size = size;
    for (name, figure) in edges {
        size += &format!(", {name} {}", length(figure.is));
        figures.push(figure);
    }
    // Where it stands may be from elsewhere than its size, as may the step of its copies.
    figures.extend(
        shape
            .at
            .iter()
            .chain(rows.iter().flat_map(|row| &row.step))
            .filter(|figure| figure.is != 0),
    );
    Told {
        what: capital(&format!("{before} {form}{times}")),
        size,
        from: sources(&figures),
    }
}

fn of_pins(pins: &Pins) -> Told {
    let kind = match pins.kind {
        PinKind::Straight => "Straight pins",
        PinKind::Gull => "Gull-wing pins",
        PinKind::J => "J pins",
        PinKind::Flat => "Flat pins",
        PinKind::Without => "No pins",
    };
    let pads = match pins.pads.is_empty() {
        true => String::new(),
        false => format!(", {}", pins.pads.join(" ")),
    };
    let mut size = match &pins.size[..] {
        [] => String::new(),
        [one] => format!("⌀ {} mm", length(one.is)),
        all => format!("{} mm", times_of(all)),
    };
    let mut figures = pins.size.clone();
    let ends = [("below the board", pins.below), ("foot", pins.foot)];
    for (name, figure) in ends.into_iter().filter(|(_, figure)| figure.is != 0) {
        size += &format!(", {} {name}", length(figure.is));
        figures.push(figure);
    }
    if !pins.span.is_empty() {
        size += &format!(", {} tip to tip", times_of(&pins.span));
        figures.extend(&pins.span);
    }
    let mut from = sources(&figures);
    if from.is_empty() {
        from.push(pins.from);
    }
    Told {
        what: format!("{kind}{pads}"),
        size,
        from,
    }
}

fn times_of(all: &[Figure]) -> String {
    let all: Vec<String> = all.iter().map(|figure| length(figure.is)).collect();
    all.join(" × ")
}

fn length(is: Nm) -> String {
    ((to_mm(is) * 1000.0).round() / 1000.0).to_string()
}

fn range(size: Size) -> String {
    match size.least == size.most {
        true => length(size.usual),
        false => format!("{}–{}", length(size.least), length(size.most)),
    }
}

fn sources(figures: &[Figure]) -> Vec<usize> {
    let mut all = vec![];
    for figure in figures {
        if !all.contains(&figure.from) {
            all.push(figure.from);
        }
    }
    all.sort_unstable();
    all
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|letter| letter.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
