//! Reading the Gerber files that KiCad plots, as far as KiCad uses the format.

use std::collections::HashMap;
use std::path::Path;

use ecad_model::*;

use crate::outlines::{Dot, Line, area, line};

#[derive(Default, Clone)]
pub struct Drawn {
    pub net: String,
    /// Reference and pad number.
    pub pad: Option<(String, String)>,
    /// Its two ends and its middle.
    pub at: (Point, Point, Point),
    pub dots: Vec<Dot>,
}

/// What a Gerber file from KiCad draws, with y pointing down again.
#[derive(Default)]
pub struct Gerber {
    pub flashes: Vec<Drawn>,
    pub lines: Vec<Drawn>,
    /// Pads, or areas by net, each with its area in square millimetres.
    pub regions: Vec<(Drawn, f64)>,
}

impl Gerber {
    pub fn read(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap();
        let mut reader = Reader::default();
        text.lines().for_each(|line| reader.read_line(line));
        reader.found
    }

    pub fn lines_of_no_pad(&self) -> Vec<Line> {
        let lines = self.lines.iter().filter(|l| l.pad.is_none());
        lines
            .map(|l| {
                let width = (l.dots[0].1 * 2.0).round() as i64;
                line(l.at.0, l.at.1, Some(l.at.2), width, l.net.clone())
            })
            .collect()
    }
}

/// The parts of each aperture macro.
type Macros = HashMap<String, Vec<String>>;

/// The state that a Gerber file changes line by line.
#[derive(Default)]
struct Reader {
    found: Gerber,
    macros: Macros,
    /// The macro whose parts are being read.
    open_macro: Option<String>,
    apertures: HashMap<String, Vec<Dot>>,
    tool: String,
    net: String,
    pad: Option<(String, String)>,
    at: Point,
    region: Option<Vec<Point>>,
    clockwise: bool,
}

impl Reader {
    fn read_line(&mut self, line: &str) {
        if let Some(name) = &self.open_macro {
            // A part of a macro may run over several lines and ends with a star.
            let parts = self.macros.get_mut(name).unwrap();
            parts.last_mut().unwrap().push_str(line.trim_end_matches(['%', '*']));
            if line.ends_with('*') {
                parts.push(String::new());
            } else if line.ends_with('%') {
                self.open_macro = None;
            }
            return;
        }
        let body = line.trim_matches('%').trim_end_matches('*');
        if let Some(name) = body.strip_prefix("AM") {
            self.macros.insert(name.into(), vec![String::new()]);
            self.open_macro = Some(name.into());
        } else if let Some(definition) = body.strip_prefix("ADD") {
            self.add_aperture(definition);
        } else if body.starts_with('T') {
            self.read_attribute(body);
        } else if matches!(body, "G02" | "G03") {
            self.clockwise = body == "G02";
        } else if body == "G36" {
            self.region = Some(Vec::new());
        } else if body == "G37" {
            self.end_region();
        } else if body.starts_with('D') {
            self.tool = body.into();
        } else if body.starts_with(['X', 'Y', 'G'])
            && let Some(operation) = body.rfind('D')
        {
            self.operate(body, &body[operation..]);
        }
    }

    fn add_aperture(&mut self, definition: &str) {
        let split = definition.find(|c: char| !c.is_ascii_digit()).unwrap();
        let (number, rest) = definition.split_at(split);
        let (kind, values) = rest.split_once(',').unwrap_or((rest, ""));
        let values: Vec<f64> = values.split('X').filter_map(|v| v.parse().ok()).collect();
        self.apertures
            .insert(format!("D{number}"), aperture_dots(kind, &values, &self.macros));
    }

    /// Reads which net and pad the next things belong to.
    fn read_attribute(&mut self, body: &str) {
        if let Some(name) = body.strip_prefix("TO.N,") {
            self.net = unescape(name).replace("N/C", "");
        } else if let Some(name) = body.strip_prefix("TO.P,") {
            let mut parts = name.split(',').map(unescape);
            self.pad = Some((parts.next().unwrap(), parts.next().unwrap_or_default()));
        } else if let Some(name) = body.strip_prefix("TO.C,") {
            // On inner layers only the footprint is named.
            self.pad = Some((unescape(name), String::new()));
        }
        if matches!(body, "TD" | "TD.N") {
            self.net.clear();
        }
        if matches!(body, "TD" | "TD.P" | "TD.C") {
            self.pad = None;
        }
    }

    fn end_region(&mut self) {
        let points = self.region.take().unwrap();
        let dots: Vec<Dot> = points.iter().map(|&p| (p, 0.0)).collect();
        let drawn = self.drawn(Default::default(), &dots);
        self.found.regions.push((drawn, area(&points)));
    }

    /// Moves to a place, and draws a line on the way or flashes the aperture there.
    fn operate(&mut self, body: &str, operation: &str) {
        let from = self.at;
        let to = Point::new(
            value(body, 'X').unwrap_or(from.x),
            value(body, 'Y').map_or(from.y, |y| -y),
        );
        let mut middle = Point::new((from.x + to.x) / 2, (from.y + to.y) / 2);
        if let (Some(i), Some(j)) = (value(body, 'I'), value(body, 'J')) {
            middle = middle_of_arc(from, to, from + Point::new(i, -j), self.clockwise);
            if let Some(points) = &mut self.region {
                let arc = Arc3 {
                    start: from,
                    mid: middle,
                    end: to,
                };
                points.extend(arc.flatten(1000));
            }
        }
        match (operation, &mut self.region) {
            ("D01" | "D02", Some(points)) => points.push(to),
            ("D01", None) => {
                let drawn = self.drawn((from, to, middle), &self.apertures[&self.tool]);
                self.found.lines.push(drawn);
            }
            ("D03", _) => {
                let drawn = self.drawn((to, to, to), &self.apertures[&self.tool]);
                self.found.flashes.push(drawn);
            }
            _ => {}
        }
        self.at = to;
    }

    fn drawn(&self, at: (Point, Point, Point), dots: &[Dot]) -> Drawn {
        Drawn {
            net: self.net.clone(),
            pad: self.pad.clone(),
            at,
            dots: dots.to_vec(),
        }
    }
}

/// The number behind a letter, as in `X1200Y-50D01`.
fn value(body: &str, axis: char) -> Option<i64> {
    let rest = &body[body.find(axis)? + 1..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn middle_of_arc(from: Point, to: Point, centre: Point, clockwise: bool) -> Point {
    let angle = |p: Point| ((p - centre).y as f64).atan2((p - centre).x as f64);
    let tau = std::f64::consts::TAU;
    let turn = (angle(to) - angle(from)).rem_euclid(tau);
    let turn = if clockwise { turn } else { turn - tau };
    let radius = from.distance(centre);
    let (s, c) = (angle(from) + turn / 2.0).sin_cos();
    centre + Point::new((c * radius).round() as i64, (s * radius).round() as i64)
}

/// Undoes the `\uXXXX` that Gerber attributes use.
fn unescape(text: &str) -> String {
    let mut parts = text.split("\\u");
    let mut out = parts.next().unwrap().to_owned();
    for p in parts {
        out.push(char::from_u32(u32::from_str_radix(&p[..4], 16).unwrap()).unwrap());
        out.push_str(&p[4..]);
    }
    out
}

/// A dot from a place and a width in millimetres, with y pointing down.
fn dot(x: f64, y: f64, width: f64) -> Dot {
    (Point::mm(x, -y), width / 2.0 * 1e6)
}

/// The outline of an aperture as dots round the origin.
fn aperture_dots(kind: &str, v: &[f64], macros: &Macros) -> Vec<Dot> {
    match kind {
        "C" => vec![dot(0.0, 0.0, v[0])],
        "R" => corners(v[0], v[1]).map(|(x, y)| dot(x, y, 0.0)).to_vec(),
        "O" => {
            let d = v[0].min(v[1]);
            let (x, y) = ((v[0] - d) / 2.0, (v[1] - d) / 2.0);
            vec![dot(x, y, d), dot(-x, -y, d)]
        }
        name => {
            let parts = macros[name].iter();
            parts
                .filter(|part| !part.is_empty() && !part.starts_with("0 "))
                .flat_map(|part| macro_part_dots(part, v))
                .collect()
        }
    }
}

fn corners(width: f64, height: f64) -> [(f64, f64); 4] {
    let (x, y) = (width / 2.0, height / 2.0);
    [(x, y), (-x, y), (x, -y), (-x, -y)]
}

/// One part of a macro, whose numbers may be sums of the values given to the aperture.
fn macro_part_dots(part: &str, given: &[f64]) -> Vec<Dot> {
    let one = |t: &str| {
        t.strip_prefix('$')
            .map_or_else(|| t.parse().unwrap(), |n| given[n.parse::<usize>().unwrap() - 1])
    };
    let n: Vec<f64> = part.split(',').map(|t| t.split('+').map(one).sum()).collect();
    let (dots, turn) = match n[0] as i64 {
        1 => (vec![dot(n[3], n[4], n[2])], n.get(5).copied().unwrap_or(0.0)),
        4 => {
            let (turn, points) = n[3..].split_last().unwrap();
            let points = points.as_chunks().0.iter();
            (points.map(|&[x, y]| dot(x, y, 0.0)).collect(), *turn)
        }
        20 => (vec![dot(n[3], n[4], 0.0), dot(n[5], n[6], 0.0)], n[7]),
        21 => {
            let c = corners(n[2], n[3]).map(|(x, y)| dot(n[4] + x, n[5] + y, 0.0));
            (c.to_vec(), n[6])
        }
        other => panic!("aperture part {other}"),
    };
    dots.into_iter().map(|(p, r)| (p.rotated(turn), r)).collect()
}
