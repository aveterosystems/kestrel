//! The apertures of one file: circles, boxes and ovals as they are, and a macro for the rest.

use std::collections::HashMap;
use std::fmt::Write;

use ecad_model::{Nm, Point, Polygon};

use super::frame::decimal;
use crate::image::{Aperture, Disc, tangents, twice_area};

/// The most corners the standard allows an outline in a macro.
const MOST_CORNERS: usize = 5000;

type Key = (Aperture, Option<&'static str>);

/// Every aperture used so far, each with its number.
#[derive(Default)]
pub(super) struct Apertures {
    codes: HashMap<Key, usize>,
    macros: HashMap<Aperture, String>,
    definitions: String,
    function: Option<&'static str>,
}

impl Apertures {
    /// The number of an aperture for this function.
    pub(super) fn code(&mut self, aperture: &Aperture, function: Option<&'static str>) -> usize {
        let key = (aperture.clone(), function);
        if let Some(&code) = self.codes.get(&key) {
            return code;
        }
        let code = 10 + self.codes.len();
        let shape = simple(aperture).unwrap_or_else(|| self.macro_name(aperture));
        set_function(&mut self.definitions, &mut self.function, function);
        let _ = writeln!(self.definitions, "%ADD{code}{shape}*%");
        self.codes.insert(key, code);
        code
    }

    /// The definitions, in the order the file needs them.
    pub(super) fn finish(mut self) -> String {
        set_function(&mut self.definitions, &mut self.function, None);
        self.definitions
    }

    fn macro_name(&mut self, aperture: &Aperture) -> String {
        if let Some(name) = self.macros.get(aperture) {
            return name.clone();
        }
        let name = format!("{}{}", kind(aperture), self.macros.len() + 1);
        let _ = write!(self.definitions, "%AM{name}*");
        write_macro(&mut self.definitions, aperture);
        self.definitions.push_str("%\n");
        self.macros.insert(aperture.clone(), name.clone());
        name
    }
}

/// Sets or clears the aperture function that what follows gets.
pub(super) fn set_function(out: &mut String, now: &mut Option<&'static str>, to: Option<&'static str>) {
    if *now != to {
        let _ = match to {
            Some(function) => writeln!(out, "%TA.AperFunction,{function}*%"),
            None => writeln!(out, "%TD.AperFunction*%"),
        };
        *now = to;
    }
}

/// Whether the standard allows this shape as a macro.
pub(super) fn fits_macro(aperture: &Aperture) -> bool {
    match aperture {
        Aperture::Hull(_) => true,
        Aperture::Areas(areas) => areas.iter().flatten().all(|r| r.len() < MOST_CORNERS),
    }
}

/// A shape the standard has a letter for.
fn simple(aperture: &Aperture) -> Option<String> {
    let Aperture::Hull(discs) = aperture else {
        return None;
    };
    let width = discs.first()?.width;
    let span = |of: fn(&Disc) -> Nm| {
        let all = discs.iter().map(of);
        (all.clone().min().unwrap_or(0), all.max().unwrap_or(0))
    };
    let (x, y) = (span(|d| d.at.x), span(|d| d.at.y));
    // Half of an odd size is rounded, so the middle may be off by one.
    let centred = (x.0 + x.1).abs() <= 1 && (y.0 + y.1).abs() <= 1;
    if !centred || discs.iter().any(|d| d.width != width) {
        return None;
    }
    let size = (decimal(x.1 - x.0 + width), decimal(y.1 - y.0 + width));
    let at_corner = |p: Point| [x.0, x.1].contains(&p.x) && [y.0, y.1].contains(&p.y);
    match discs.len() {
        1 => Some(format!("C,{}", size.0)),
        2 if x.0 == x.1 || y.0 == y.1 => Some(format!("O,{}X{}", size.0, size.1)),
        4 if width == 0 && discs.iter().all(|d| at_corner(d.at)) => Some(format!("R,{}X{}", size.0, size.1)),
        _ => None,
    }
}

/// The first part of a macro's name, for people who read the file.
fn kind(aperture: &Aperture) -> &'static str {
    match aperture {
        Aperture::Areas(_) => "Custom",
        Aperture::Hull(discs) => match (discs.len(), discs.iter().all(|d| d.width > 0)) {
            (2, _) => "Oval",
            (4, true) => "RoundRect",
            (4, false) => "Box",
            _ => "Chamfered",
        },
    }
}

fn write_macro(out: &mut String, aperture: &Aperture) {
    match aperture {
        Aperture::Hull(discs) => {
            let corners = tangents(discs).concat();
            let corner = |[x, y]: [f64; 2]| Point::new(x.round() as Nm, y.round() as Nm);
            write_outline(out, corners.into_iter().map(corner).collect(), true);
            for d in discs.iter().filter(|d| d.width > 0) {
                let (x, y) = (decimal(d.at.x), decimal(-d.at.y));
                let _ = write!(out, "\n1,1,{},{x},{y}*", decimal(d.width));
            }
        }
        Aperture::Areas(areas) => {
            // A hole clears all that is under it, so what stands inside one comes after it.
            let mut areas: Vec<&Polygon> = areas.iter().collect();
            areas.sort_by_key(|a| std::cmp::Reverse(a.first().map_or(0, |r| twice_area(r).abs())));
            for area in areas {
                for (i, ring) in area.iter().enumerate() {
                    write_outline(out, ring.clone(), i == 0);
                }
            }
        }
    }
}

fn write_outline(out: &mut String, mut ring: Vec<Point>, dark: bool) {
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    if ring.len() < 3 {
        return;
    }
    let _ = write!(out, "\n4,{},{}", u8::from(dark), ring.len());
    for p in ring.iter().chain(ring.first()) {
        let _ = write!(out, ",{},{}", decimal(p.x), decimal(-p.y));
    }
    // The last number is an angle the shape is turned by.
    out.push_str(",0*");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(points: &[(Nm, Nm)], width: Nm, angle: f64) -> Aperture {
        let discs = points.iter().map(|&(x, y)| Disc {
            at: Point::new(x, y),
            width,
        });
        Aperture::hull(discs, angle)
    }

    #[test]
    fn upright_shapes_need_no_macro() {
        let corners = [
            (-500_000, -200_001),
            (500_000, -200_001),
            (500_000, 200_000),
            (-500_000, 200_000),
        ];
        let mut all = Apertures::default();
        for (aperture, text) in [
            (band(&corners, 0, 0.0), "R,1X0.400001"),
            (band(&corners, 0, 90.0), "R,0.400001X1"),
            (band(&[(-300_000, 0), (300_000, 0)], 400_000, 180.0), "O,1X0.4"),
            (Aperture::circle(0), "C,0"),
        ] {
            assert_eq!(simple(&aperture).as_deref(), Some(text));
            all.code(&aperture, None);
        }
        let turned = band(&corners, 0, 45.0);
        assert_eq!(simple(&turned), None);
        assert_eq!(all.code(&turned, None), 14);
        assert_eq!(all.code(&turned, Some("ViaPad")), 15);
        assert_eq!(all.code(&turned, None), 14);
        let text = all.finish();
        assert_eq!(text.matches("%AM").count(), 1);
        assert!(
            text.ends_with("%TA.AperFunction,ViaPad*%\n%ADD15Box1*%\n%TD.AperFunction*%\n"),
            "{text}"
        );
    }
}
