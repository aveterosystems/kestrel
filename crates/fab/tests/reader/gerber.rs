//! Reads a Gerber file as one picture, and notes what breaks the specification (revision 2022.02).

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;

use i_overlay::core::overlay_rule::OverlayRule;

use super::areas::{self, Ring, Spot};
use super::contour::{self, Whole};
use super::macros::{self, Macro};

/// What a file shows and says.
#[derive(Default)]
pub struct Picture {
    /// The joined image, in nanometres.
    pub area: Vec<Ring>,
    /// File attributes by name, such as `.FileFunction`, with their fields.
    pub attributes: BTreeMap<String, Vec<String>>,
    pub faults: Vec<String>,
    /// Which net, pin or part each object belongs to, as `(attribute, value, count)`.
    pub owners: BTreeMap<(String, String), usize>,
    pub functions: BTreeMap<String, usize>,
    pub objects: usize,
}

struct Aperture {
    shape: Vec<Ring>,
    /// The width when it is a plain circle, which is all that may be drawn with.
    circle: Option<f64>,
    function: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Unset,
    Line,
    Clockwise,
    Anticlockwise,
}

struct Reader {
    out: Picture,
    /// Nanometres in one step of the coordinates.
    step: Option<f64>,
    unit: Option<f64>,
    macros: HashMap<String, Macro>,
    apertures: HashMap<u32, Aperture>,
    current: Option<u32>,
    at: Option<Whole>,
    way: Way,
    any_quadrant: bool,
    dark: bool,
    region: Option<Vec<Whole>>,
    /// Object and aperture attributes in force.
    held: BTreeMap<String, String>,
    layers: Vec<(bool, Vec<Ring>)>,
    ended: bool,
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
        layers: vec![],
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
    fn fault(&mut self, text: impl Into<String>) {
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
        let mut area: Vec<Ring> = vec![];
        for (dark, rings) in std::mem::take(&mut self.layers) {
            let rule = if dark {
                OverlayRule::Union
            } else {
                OverlayRule::Difference
            };
            let rings = areas::union(&rings);
            area = if area.is_empty() && dark {
                rings
            } else {
                areas::combine(&area, &rings, rule)
            };
        }
        self.out.area = area;
        self.out
    }

    fn extended(&mut self, words: &str) {
        let Some(words) = words.strip_suffix('*') else {
            return self.fault(format!("no * at the end of {words}"));
        };
        let (code, rest) = words.split_at(words.len().min(2));
        match code {
            "FS" => self.format(rest),
            "MO" => self.unit = Some(if rest == "MM" { 1e6 } else { 25.4e6 }),
            "LP" => self.dark = rest == "D",
            "AM" => {
                let mut blocks = rest.split('*').map(str::to_owned);
                let name = blocks.next().unwrap_or_default();
                let plain = |c: char| c.is_ascii_alphanumeric() || "._$".contains(c);
                if name.is_empty()
                    || name.len() > 127
                    || !name.chars().all(plain)
                    || name.starts_with(|c: char| c.is_ascii_digit())
                {
                    self.fault(format!("macro name {name}"));
                }
                let blocks = blocks.collect();
                if self.macros.insert(name.clone(), Macro { blocks }).is_some() {
                    self.fault(format!("macro {name} is there twice"));
                }
            }
            "AD" => self.define(rest),
            "TF" => {
                let (name, fields) = attribute(rest);
                if self.out.objects > 0 {
                    self.fault(format!("{name} comes after the first object"));
                }
                self.out.attributes.insert(name, fields);
            }
            "TA" | "TO" => {
                let (name, fields) = attribute(rest);
                if name == ".P" {
                    let function = self.out.attributes.get(".FileFunction").cloned().unwrap_or_default();
                    if function.first().is_none_or(|f| f != "Copper") || function.last().is_some_and(|f| f == "Inr") {
                        self.fault(".P away from the outer copper");
                    }
                }
                self.held.insert(name, fields.join(","));
            }
            "TD" if rest.is_empty() => self.held.clear(),
            "TD" => {
                if self.held.remove(rest).is_none() {
                    self.fault(format!("{rest} is deleted but not there"));
                }
            }
            _ => self.fault(format!("unknown command {code}")),
        }
    }

    fn format(&mut self, rest: &str) {
        let digits = rest.strip_prefix("LAX").and_then(|r| r.split_once('Y'));
        match digits {
            Some((x, y)) if x == y && x.starts_with('4') && ["5", "6"].contains(&&x[1..]) => {
                let decimals: i32 = x[1..].parse().unwrap();
                self.step = Some(10f64.powi(-decimals));
            }
            _ => self.fault(format!("format {rest}")),
        }
    }

    fn define(&mut self, rest: &str) {
        let Some(unit) = self.unit else {
            return self.fault("an aperture before the unit");
        };
        let rest = rest.strip_prefix('D').unwrap_or(rest);
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let code: u32 = rest[..end].parse().unwrap_or(0);
        if code < 10 || self.apertures.contains_key(&code) {
            self.fault(format!("aperture number {code}"));
        }
        let (name, given) = rest[end..].split_once(',').unwrap_or((&rest[end..], ""));
        let given: Vec<f64> = given
            .split('X')
            .filter(|g| !g.is_empty())
            .map(|g| g.parse().unwrap_or(f64::NAN))
            .collect();
        let size = |i: usize| given.get(i).copied().unwrap_or(f64::NAN) * unit;
        if given.iter().any(|g| g.is_nan()) || (name != "C" && "RO".contains(name) && given.contains(&0.0)) {
            self.fault(format!("sizes of aperture {code}"));
        }
        let mut circle = None;
        let shape = match name {
            "C" => {
                circle = Some(size(0));
                vec![areas::disc((0.0, 0.0), size(0))]
            }
            "R" => {
                let (x, y) = (size(0) / 2.0, size(1) / 2.0);
                vec![areas::ring([(-x, -y), (x, -y), (x, y), (-x, y)])]
            }
            "O" => {
                let (x, y) = (size(0), size(1));
                let half = ((x - y).max(0.0) / 2.0, (y - x).max(0.0) / 2.0);
                vec![areas::capsule((-half.0, -half.1), half, x.min(y))]
            }
            _ => match self.macros.get(name) {
                Some(wanted) => macros::picture(wanted, &given, unit, &mut self.out.faults),
                None => return self.fault(format!("no macro {name}")),
            },
        };
        let function = self.held.get(".AperFunction").cloned().unwrap_or_default();
        self.apertures.insert(
            code,
            Aperture {
                shape,
                circle,
                function,
            },
        );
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
        self.object(vec![shape], function);
    }

    fn object(&mut self, shape: Vec<Ring>, function: String) {
        self.out.objects += 1;
        *self.out.functions.entry(function).or_default() += 1;
        for (name, value) in &self.held {
            if name != ".AperFunction" {
                *self.out.owners.entry((name.clone(), value.clone())).or_default() += 1;
            }
        }
        match self.layers.last_mut() {
            Some((dark, rings)) if *dark == self.dark => rings.extend(shape),
            _ => self.layers.push((self.dark, shape)),
        }
    }
}

fn attribute(text: &str) -> (String, Vec<String>) {
    let mut fields = text.split(',').map(str::to_owned);
    (fields.next().unwrap_or_default(), fields.collect())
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
    let found = areas::size(&picture.area) / 1e12;
    assert!((found - exact).abs() < 0.01, "{found} {exact}");
    assert!(
        picture.faults.iter().all(|f| f.starts_with("no .")),
        "{:?}",
        picture.faults
    );
    assert_eq!(picture.objects, 4);
}
