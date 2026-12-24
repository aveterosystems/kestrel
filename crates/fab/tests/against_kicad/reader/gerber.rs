//! Reads a Gerber file as one picture, and notes what breaks the specification (revision 2022.02).

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;

use i_overlay::core::overlay_rule::OverlayRule;

use super::areas::{self, Area, Ring, Spot};
use super::contour::{self, Whole};
use super::macros::Macro;

/// What a file shows and says.
#[derive(Default)]
pub struct Picture {
    /// File attributes by name, such as `.FileFunction`, with their fields.
    pub attributes: BTreeMap<String, Vec<String>>,
    pub faults: Vec<String>,
    /// Which net, pin or part each object belongs to, as `(attribute, value, count)`.
    pub owners: BTreeMap<(String, String), usize>,
    pub functions: BTreeMap<String, usize>,
    pub objects: usize,
    /// What is drawn, in nanometres, and whether it is dark.
    layers: Vec<(bool, Vec<Area>)>,
}

impl Picture {
    /// The joined image, in nanometres.
    pub fn area(&self) -> Area {
        let mut area: Area = vec![];
        for (dark, shapes) in &self.layers {
            let rule = if *dark {
                OverlayRule::Union
            } else {
                OverlayRule::Difference
            };
            let rings = areas::union(shapes);
            area = if area.is_empty() && *dark {
                rings
            } else {
                areas::combine(&area, &rings, rule)
            };
        }
        area
    }
}

pub(super) struct Aperture {
    pub(super) shape: Vec<Ring>,
    /// The width when it is a plain circle, which is all that may be drawn with.
    pub(super) circle: Option<f64>,
    pub(super) function: String,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Way {
    Unset,
    Line,
    Clockwise,
    Anticlockwise,
}

pub(super) struct Reader {
    pub(super) out: Picture,
    /// Nanometres in one step of the coordinates.
    pub(super) step: Option<f64>,
    pub(super) unit: Option<f64>,
    pub(super) macros: HashMap<String, Macro>,
    pub(super) apertures: HashMap<u32, Aperture>,
    pub(super) current: Option<u32>,
    pub(super) at: Option<Whole>,
    pub(super) way: Way,
    pub(super) any_quadrant: bool,
    pub(super) dark: bool,
    pub(super) region: Option<Vec<Whole>>,
    /// Object and aperture attributes in force.
    pub(super) held: BTreeMap<String, String>,
    pub(super) ended: bool,
}

pub fn read(text: &str) -> Picture {
    let mut reader = Reader {
        out: Picture::default(),
        step: None,
        unit: None,
        macros: HashMap::new(),
        apertures: HashMap::new(),
        current: None,
        at: None,
        way: Way::Unset,
        any_quadrant: false,
        dark: true,
        region: None,
        held: BTreeMap::new(),
        ended: false,
    };
    // Extended commands stand between two `%`.
    for (i, part) in text.split('%').enumerate() {
        let words = part.replace(['\n', '\r'], "");
        if i % 2 == 1 {
            reader.extended(&words);
        } else {
            words.split_terminator('*').for_each(|w| reader.word(w));
        }
    }
    reader.finish()
}

impl Reader {
    pub(super) fn fault(&mut self, text: impl Into<String>) {
        self.out.faults.push(text.into());
    }

    fn finish(mut self) -> Picture {
        if !self.ended {
            self.fault("no M02 at the end");
        }
        if self.region.is_some() {
            self.fault("a region is still open at the end");
        }
        for needed in [".FileFunction", ".GenerationSoftware", ".CreationDate", ".ProjectId"] {
            if !self.out.attributes.contains_key(needed) {
                self.fault(format!("no {needed}"));
            }
        }
        self.out
    }

    fn word(&mut self, word: &str) {
        if self.ended {
            return self.fault("something after M02");
        }
        match word {
            "G01" => self.way = Way::Line,
            "G02" => self.way = Way::Clockwise,
            "G03" => self.way = Way::Anticlockwise,
            "G75" => self.any_quadrant = true,
            "G36" => self.region = Some(vec![]),
            "G37" => {
                self.close_contour();
                if self.region.take().is_none() {
                    self.fault("G37 without G36");
                }
            }
            "M02" => self.ended = true,
            _ if word.starts_with("G04") => {}
            _ if word.starts_with('D') => {
                let code = word[1..].parse().unwrap_or(0);
                if !self.apertures.contains_key(&code) || self.region.is_some() {
                    self.fault(format!("aperture {code} is taken"));
                }
                self.current = Some(code);
            }
            _ => self.operation(word),
        }
    }

    fn operation(&mut self, word: &str) {
        let (Some(step), Some(unit)) = (self.step, self.unit) else {
            return self.fault("an object before the format and unit");
        };
        // From steps of the coordinates to nanometres.
        let scale = step * unit;
        let mut at = self.at;
        let mut offset = (0i64, 0i64);
        let mut operation = 0;
        let mut left = word;
        while let Some(letter) = left.chars().next() {
            let end = left[1..]
                .find(|c: char| c.is_ascii_uppercase())
                .map_or(left.len(), |i| i + 1);
            let Ok(number) = left[1..end].parse::<i32>() else {
                return self.fault(format!("number in {word}"));
            };
            let nanometres = (f64::from(number) * scale).round() as i64;
            match letter {
                'X' => at = Some((nanometres, at.map_or(0, |a| a.1))),
                'Y' => at = Some((at.map_or(0, |a| a.0), nanometres)),
                'I' => offset.0 = nanometres,
                'J' => offset.1 = nanometres,
                'D' => operation = number,
                _ => return self.fault(format!("letter in {word}")),
            }
            left = &left[end..];
        }
        let Some(to) = at else {
            return self.fault(format!("no place in {word}"));
        };
        match operation {
            1 => self.draw(to, offset),
            2 => {
                self.close_contour();
                if let Some(points) = &mut self.region {
                    *points = vec![to];
                }
            }
            3 if self.region.is_none() => self.flash(to),
            _ => self.fault(format!("operation in {word}")),
        }
        self.at = Some(to);
    }

    fn flash(&mut self, at: Whole) {
        let Some(aperture) = self.current.and_then(|c| self.apertures.get(&c)) else {
            return self.fault("a flash without an aperture");
        };
        let shape = aperture.shape.iter().map(|r| {
            let moved = r.iter().map(|p| (p.x as f64 + at.0 as f64, p.y as f64 + at.1 as f64));
            let mut out: Ring = moved.map(|(x, y)| [x as i64, y as i64].into()).collect();
            if areas::signed_area(&out) > 0.0 && areas::signed_area(r) < 0.0 {
                out.reverse();
            }
            out
        });
        let (shape, function) = (shape.collect(), aperture.function.clone());
        self.object(shape, function);
    }

    fn draw(&mut self, to: Whole, offset: Whole) {
        let Some(from) = self.at else {
            return self.fault("a line from nowhere");
        };
        let spot = |p: Whole| (p.0 as f64, p.1 as f64);
        let bend = self.bend(spot(from), spot(to), offset);
        if let Some(points) = &mut self.region {
            if let Some((centre, radius, start, by)) = bend {
                let path = areas::arc(centre, radius, start, by);
                let inner = &path[1..path.len() - 1];
                points.extend(inner.iter().map(|p| (p.0.round() as i64, p.1.round() as i64)));
            }
            return points.push(to);
        }
        let Some(aperture) = self.current.and_then(|c| self.apertures.get(&c)) else {
            return self.fault("a line without an aperture");
        };
        let Some(width) = aperture.circle else {
            return self.fault("a line drawn with something other than a circle");
        };
        let function = aperture.function.clone();
        let shape = match bend {
            Some((centre, radius, start, by)) => areas::thick_arc(centre, radius, start, by, width),
            None => vec![areas::capsule(spot(from), spot(to), width)],
        };
        self.object(shape, function);
    }

    /// Middle, radius, start and turn of the arc to the next place, or `None` when it is straight.
    fn bend(&mut self, a: Spot, b: Spot, offset: Whole) -> Option<(Spot, f64, f64, f64)> {
        if self.way == Way::Unset {
            self.fault("a line before G01, G02 or G03");
        }
        if self.way == Way::Line || self.way == Way::Unset {
            return None;
        }
        if !self.any_quadrant {
            self.fault("an arc before G75");
        }
        let centre = (a.0 + offset.0 as f64, a.1 + offset.1 as f64);
        let polar = |p: Spot| {
            (
                (p.0 - centre.0).hypot(p.1 - centre.1),
                (p.1 - centre.1).atan2(p.0 - centre.0),
            )
        };
        let ((r1, start), (r2, end)) = (polar(a), polar(b));
        // Rounding of the three places moves the ends by a few steps at most.
        if (r1 - r2).abs() > 50.0 {
            self.fault(format!("an arc whose ends are {r1:.0} and {r2:.0} nm from its middle"));
        }
        let mut by = (end - start).rem_euclid(TAU);
        if a == b {
            by = TAU;
        }
        if self.way == Way::Clockwise {
            by = if a == b { -TAU } else { by - TAU };
        }
        Some((centre, r1, start, by))
    }

    fn close_contour(&mut self) {
        let Some(points) = self.region.as_mut().map(std::mem::take) else {
            return;
        };
        if points.is_empty() {
            return;
        }
        let faults = contour::faults(&points);
        self.out.faults.extend(faults);
        let shape = areas::ring(points.iter().map(|p| (p.0 as f64, p.1 as f64)));
        let function = self.held.get(".AperFunction").cloned().unwrap_or_default();
        // A contour that crosses itself covers all it goes around, whichever way round each part runs.
        let shape = areas::combine(&[shape], &[], OverlayRule::Subject);
        self.object(shape, function);
    }

    fn object(&mut self, shape: Vec<Ring>, function: String) {
        self.out.objects += 1;
        *self.out.functions.entry(function).or_default() += 1;
        for (name, value) in &self.held {
            if name != ".AperFunction" {
                *self.out.owners.entry((name.clone(), value.clone())).or_default() += 1;
            }
        }
        match self.out.layers.last_mut() {
            Some((dark, shapes)) if *dark == self.dark => shapes.push(shape),
            _ => self.out.layers.push((self.dark, vec![shape])),
        }
    }
}

#[test]
fn a_file_with_every_kind_of_object_is_read() {
    let text = "%FSLAX46Y46*%%MOMM*%%AMTwo*1,1,1,0,0*1,0,0.5,0,0*%\
        %ADD10C,0.2*%%ADD11Two*%G75*G01*D10*X0Y0D02*X1000000Y0D01*\
        G36*X5000000Y0D02*X6000000Y0D01*Y1000000D01*X5000000D01*Y0D01*G37*\
        D11*X10000000Y0D03*D10*G03*X20000000Y0D02*X20000000Y0I1000000J0D01*M02*";
    let picture = read(text);
    let quarter = std::f64::consts::PI / 4.0;
    let line = 0.2 + quarter * 0.04;
    let ring = quarter * (1.0 - 0.25);
    let circle = quarter * (2.2 * 2.2 - 1.8 * 1.8);
    let exact = line + 1.0 + ring + circle;
    let found = areas::size(&picture.area()) / 1e12;
    assert!((found - exact).abs() < 0.01, "{found} {exact}");
    assert!(
        picture.faults.iter().all(|f| f.starts_with("no .")),
        "{:?}",
        picture.faults
    );
    assert_eq!(picture.objects, 4);
}
