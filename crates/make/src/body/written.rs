//! Writing a body as the lines that [`Body::read`] reads.

use std::fmt::{self, Write};

use ecad_model::to_mm;

use super::{Axis, Body, Figure, Form, PinKind, Pins, Row, Shape};

impl fmt::Display for Body {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (i, origin) in self.sources.iter().enumerate() {
            writeln!(f, "[{}] {origin}", i + 1)?;
        }
        if let Some(([length, width, height], from)) = &self.total {
            writeln!(f, "total {length},{width},{height} [{}]", from + 1)?;
        }
        for solid in &self.solids {
            line(f, "", &solid.shape, &format!(" {}", solid.material.name()), &solid.rows)?;
            for cut in &solid.cuts {
                line(f, "cut ", &cut.shape, "", &cut.rows)?;
            }
        }
        for pins in &self.pins {
            writeln!(f, "{pins}")?;
        }
        if !self.over.is_empty() {
            let sides: Vec<&str> = self.over.iter().map(|edge| edge.name()).collect();
            writeln!(f, "over {}", sides.join(" "))?;
        }
        if let Some(why) = &self.differs {
            writeln!(f, "differs {why}")?;
        }
        Ok(())
    }
}

/// The line of a solid or a cut. Its source is that of its length.
fn line(f: &mut fmt::Formatter, before: &str, shape: &Shape, colour: &str, rows: &[Row]) -> fmt::Result {
    let along = shape.along as usize;
    let from = shape.size[along].from;
    let figures = |all: &[Figure]| figures(all, from);
    let mut text = String::from(before);
    match &shape.form {
        Form::Box => text += "box",
        Form::Cylinder => text += "cylinder",
        Form::Outline(_) => text += "outline",
    }
    text += colour;
    if shape.along != Axis::Z {
        write!(text, " along {}", shape.along.name())?;
    }
    write!(text, " at {}", figures(&shape.at))?;
    match &shape.form {
        Form::Box | Form::Cylinder => write!(text, " size {}", figures(&shape.size))?,
        Form::Outline(points) => {
            write!(text, " long {} points", figures(&shape.size[along..=along]))?;
            for point in points {
                write!(text, " {}", figures(point))?;
            }
        }
    }
    let edges = [
        ("chamfer", shape.chamfer),
        ("round", shape.round),
        ("corners", shape.corners),
    ];
    for (name, figure) in edges.into_iter().filter(|(_, figure)| figure.is != 0) {
        write!(text, " {name} {}", figures(&[figure]))?;
    }
    for row in rows {
        write!(text, " times {} by {}", row.count, figures(&row.step))?;
    }
    writeln!(f, "{text} [{}]", from + 1)
}

impl fmt::Display for Pins {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "pins")?;
        if self.kind != PinKind::Without {
            write!(f, " {}", self.material.name())?;
        }
        write!(f, " {}", self.kind.name())?;
        if !self.size.is_empty() {
            write!(f, " size {}", figures(&self.size, self.from))?;
        }
        let single = [
            ("below", self.below),
            ("up", self.up),
            ("out", self.out),
            ("foot", self.foot),
        ];
        for (name, figure) in single.into_iter().filter(|(_, figure)| figure.is != 0) {
            write!(f, " {name} {}", figures(&[figure], self.from))?;
        }
        if !self.span.is_empty() {
            write!(f, " span {}", figures(&self.span, self.from))?;
        }
        if !self.pads.is_empty() {
            write!(f, " pads {}", self.pads.join(" "))?;
        }
        write!(f, " [{}]", self.from + 1)
    }
}

/// Figures with commas between them, those of another source than the line's with its number.
fn figures(all: &[Figure], from: usize) -> String {
    let one = |figure: &Figure| match figure.from == from {
        true => to_mm(figure.is).to_string(),
        false => format!("{}[{}]", to_mm(figure.is), figure.from + 1),
    };
    all.iter().map(one).collect::<Vec<_>>().join(",")
}
