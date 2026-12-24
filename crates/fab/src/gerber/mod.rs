//! Writing marks as a Gerber X2 file.
//!
//! - `frame`: from places on the board to the numbers in a file.
//! - `apertures`: the shapes that are flashed and drawn with.
//! - `contour`: areas with holes as one line around.
//! - `attributes`: what the file says about itself.
//!
//! The format is that of the Gerber Layer Format Specification by Ucamco, revision 2022.02.

mod apertures;
mod attributes;
mod contour;
mod frame;

use std::collections::HashSet;
use std::f64::consts::PI;
use std::fmt::Write;

use ecad_model::{Arc3, Board, LayerId, MM, Nm, Point, Polygon};

pub(crate) use attributes::{field, of_file, of_layer, project, time};

use crate::finding::{Finding, FindingKind};
use crate::image::{self, Aperture, Ink, Mark, Owner, TOLERANCE, on_circle};
use crate::options::Options;
use apertures::{Apertures, fits_macro, set_function};
use frame::{Frame, Spot};

/// Arcs with a larger radius have their middle out of reach of the file, and look straight anyway.
const LARGEST_RADIUS: f64 = 1000.0 * MM as f64;

/// The file of one layer.
pub(crate) struct LayerFile {
    pub text: String,
    /// Nothing is drawn on the layer.
    pub is_empty: bool,
    pub findings: Vec<Finding>,
}

pub(crate) fn layer(board: &Board, id: LayerId, options: &Options) -> LayerFile {
    let (marks, mut findings) = image::marks(board, id, options);
    let (function, positive) = of_layer(board, id);
    let header = of_file(board, options, &function, positive);
    let (text, left_out) = document(&header, &marks, options);
    if let (Some(at), Some(layer)) = (left_out.first(), board.layers.get(id.0 as usize)) {
        findings.push(Finding {
            kind: FindingKind::TooFar,
            what: format!("{} drawn", left_out.len()),
            layer: Some(layer.name.clone()),
            at: Some(*at),
        });
    }
    LayerFile {
        text,
        is_empty: marks.is_empty(),
        findings,
    }
}

/// A whole file, and where the marks were that it has no room for.
pub(crate) fn document(attributes: &[String], marks: &[Mark], options: &Options) -> (String, Vec<Point>) {
    let frame = Frame::new(options);
    let mut writer = Writer {
        frame,
        body: String::new(),
        apertures: Apertures::default(),
        aperture: None,
        at: None,
        function: None,
        clear: false,
        owner: Owner::default(),
        way: Way::Straight,
    };
    let left_out = marks.iter().filter_map(|m| writer.mark(m).err()).collect();
    let mut out = String::new();
    for attribute in attributes {
        let _ = writeln!(out, "%{attribute}*%");
    }
    let digits = frame.decimals;
    // Arcs may be of any length from the start, as the standard asks before the first one.
    let _ = write!(out, "%FSLAX4{digits}Y4{digits}*%\n%MOMM*%\n%LPD*%\nG75*\nG01*\n");
    out.push_str(&writer.apertures.finish());
    out.push_str(&writer.body);
    out.push_str("M02*\n");
    (out, left_out)
}

/// How the pen goes from one place to the next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Straight,
    Clockwise,
    Anticlockwise,
}

struct Writer<'a> {
    frame: Frame,
    body: String,
    apertures: Apertures,
    /// What the reader of the file holds at this point.
    aperture: Option<usize>,
    at: Option<Spot>,
    function: Option<&'static str>,
    clear: bool,
    owner: Owner<'a>,
    way: Way,
}

impl<'a> Writer<'a> {
    /// Writes a mark. The error is where it lies when that is out of reach, and then nothing is written.
    fn mark(&mut self, mark: &Mark<'a>) -> Result<(), Point> {
        let function = mark.function;
        match &mark.ink {
            Ink::Flash { aperture, at } if fits_macro(aperture) => {
                let spot = self.spot(*at)?;
                self.begin(mark);
                self.flash(aperture, function, spot);
            }
            Ink::Flash { .. } => {
                for area in mark.ink.outline() {
                    self.region(mark, &area)?;
                }
            }
            Ink::Line { start, end, width } => {
                let spots = [self.spot(*start)?, self.spot(*end)?];
                self.begin(mark);
                self.line(spots, *width, function);
            }
            Ink::Arc { arc, width } => self.arc(mark, arc, *width)?,
            Ink::Region(rings) => self.region(mark, rings)?,
        }
        Ok(())
    }

    fn spot(&self, p: Point) -> Result<Spot, Point> {
        self.frame.spot(p).ok_or(p)
    }

    /// Sets the polarity and the object attributes of what comes next.
    fn begin(&mut self, mark: &Mark<'a>) {
        if self.clear != mark.clear {
            self.clear = mark.clear;
            self.body.push_str(if mark.clear { "%LPC*%\n" } else { "%LPD*%\n" });
        }
        let (old, new) = (self.owner, mark.owner);
        self.owner = new;
        let pin = |o: Owner| {
            let (part, pin) = (o.part?, o.pin?);
            let name = pin.name.map(|n| format!(",{}", field(n))).unwrap_or_default();
            Some(format!("{},{}{name}", field(part), field(pin.number)))
        };
        if (old.pin, old.part) != (new.pin, new.part) {
            self.attribute("P", pin(old).is_some(), pin(new));
        }
        if old.net != new.net {
            // `N/C` is a word of the standard, and every other name is free text.
            self.attribute("N", old.net.is_some(), new.net.map(field));
        }
        // A pin already names its part.
        let part = |o: Owner<'a>| o.part.filter(|_| o.pin.is_none());
        if part(old) != part(new) {
            self.attribute("C", part(old).is_some(), part(new).map(field));
        }
    }

    fn attribute(&mut self, name: &str, was_set: bool, value: Option<String>) {
        let _ = match value {
            Some(value) => writeln!(self.body, "%TO.{name},{value}*%"),
            None if was_set => writeln!(self.body, "%TD.{name}*%"),
            None => Ok(()),
        };
    }

    fn take(&mut self, aperture: &Aperture, function: Option<&'static str>) {
        let code = self.apertures.code(aperture, function);
        if self.aperture != Some(code) {
            self.aperture = Some(code);
            let _ = writeln!(self.body, "D{code}*");
        }
    }

    fn flash(&mut self, aperture: &Aperture, function: Option<&'static str>, at: Spot) {
        self.take(aperture, function);
        self.operate(at, "D03");
    }

    fn operate(&mut self, at: Spot, operation: &str) {
        let _ = writeln!(self.body, "X{}Y{}{operation}*", at.0, at.1);
        self.at = Some(at);
    }

    fn move_to(&mut self, at: Spot) {
        if self.at != Some(at) {
            self.operate(at, "D02");
        }
    }

    fn go(&mut self, way: Way) {
        if self.way != way {
            self.way = way;
            self.body.push_str(match way {
                Way::Straight => "G01*\n",
                Way::Clockwise => "G02*\n",
                Way::Anticlockwise => "G03*\n",
            });
        }
    }

    fn line(&mut self, [start, end]: [Spot; 2], width: Nm, function: Option<&'static str>) {
        let pen = Aperture::circle(width);
        if start == end {
            return self.flash(&pen, function, start);
        }
        self.take(&pen, function);
        self.go(Way::Straight);
        self.move_to(start);
        self.operate(end, "D01");
    }

    fn arc(&mut self, mark: &Mark<'a>, arc: &Arc3, width: Nm) -> Result<(), Point> {
        let Some(sweep) = arc.sweep().filter(|s| s.radius < LARGEST_RADIUS) else {
            let points = arc.flatten(TOLERANCE);
            let spots: Vec<Spot> = points.iter().map(|&p| self.spot(p)).collect::<Result<_, _>>()?;
            self.begin(mark);
            spots
                .windows(2)
                .for_each(|w| self.line([w[0], w[1]], width, mark.function));
            return Ok(());
        };
        let half = on_circle(&sweep, sweep.from + sweep.by / 2.0);
        // Two halves can never be taken for a full circle, nor a full circle for nothing.
        let ends = if sweep.by.abs() > PI {
            vec![arc.start, half, arc.end]
        } else {
            vec![arc.start, arc.end]
        };
        let ends: Vec<Spot> = ends.iter().map(|&p| self.spot(p)).collect::<Result<_, _>>()?;
        let middle = self.spot(Point::new(sweep.cx.round() as Nm, sweep.cy.round() as Nm))?;
        self.begin(mark);
        for pair in ends.windows(2) {
            let [start, end] = [pair[0], pair[1]];
            if start == end {
                self.line([start, end], width, mark.function);
                continue;
            }
            self.take(&Aperture::circle(width), mark.function);
            // The board's y points down, so a rising angle turns clockwise.
            self.go(if sweep.by > 0.0 {
                Way::Clockwise
            } else {
                Way::Anticlockwise
            });
            self.move_to(start);
            let (i, j) = (middle.0 - start.0, middle.1 - start.1);
            let _ = writeln!(self.body, "X{}Y{}I{i}J{j}D01*", end.0, end.1);
            self.at = Some(end);
        }
        Ok(())
    }

    /// Fills an area. Joining it with itself first leaves edges that never touch, as the standard asks.
    fn region(&mut self, mark: &Mark<'a>, rings: &Polygon) -> Result<(), Point> {
        let mut areas = image::union(std::slice::from_ref(rings));
        // An edge may not touch itself, so squares that meet at a corner have to part.
        if areas.iter().any(meets_itself) {
            areas = image::offset(&areas, -2 * self.frame.unit);
        }
        let spots = |ring: &Vec<Point>| ring.iter().map(|&p| self.spot(p)).collect::<Result<Vec<_>, _>>();
        let areas = areas.iter().map(|rings| rings.iter().map(spots).collect());
        let areas: Vec<Vec<Vec<Spot>>> = areas.collect::<Result<_, _>>()?;
        self.begin(mark);
        for ring in areas.into_iter().filter_map(contour::single) {
            set_function(&mut self.body, &mut self.function, mark.function);
            self.go(Way::Straight);
            self.body.push_str("G36*\n");
            self.operate(ring[0], "D02");
            for &to in ring[1..].iter().chain(&ring[..1]) {
                self.operate(to, "D01");
            }
            self.body.push_str("G37*\n");
            self.at = None;
        }
        Ok(())
    }
}

fn meets_itself(area: &Polygon) -> bool {
    let mut seen = HashSet::new();
    area.iter().flatten().any(|p| !seen.insert((p.x, p.y)))
}

#[cfg(test)]
mod tests;
