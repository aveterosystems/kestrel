//! Reading a body from lines of text, one for each solid, so that a person and the assistant write it the same way:
//!
//! ```text
//! [1] G2RL datasheet, page 3
//! [2] assumed: the drawing gives no radius
//! total 29±0.1,12.7,15.7 [1]
//! box black at 14.5,0,0.3 size 29,12.7,15.4 round 0.3[2] [1]
//! cut box at 14.5,6.35,0.3 size 2,1,1 times 3 by 5,0,0 [1]
//! pins metal straight size 0.5,1 below 3.5 up 1 [1]
//! ```
//!
//! A number in square brackets names a source: behind a size for that size, and on its own for the rest of the line.

use std::collections::HashMap;

use ecad_model::mm;

use super::{Axis, Body, Cut, Edge, Figure, Form, Material, Origin, PinKind, Pins, Row, Shape, Solid};
use crate::footprint::Size;

/// The words that sizes and places follow.
const WORDS: [&str; 15] = [
    "at", "size", "along", "chamfer", "round", "corners", "long", "points", "times", "pads", "below", "up", "out",
    "foot", "span",
];

/// Where each number of a source is in the list of them.
type Sources = HashMap<usize, usize>;

impl Body {
    /// Reads the lines of a description. What is wrong with any of them is said for all at once, by their numbers.
    pub fn read(text: &str) -> Result<Self, String> {
        let lines = text.lines().enumerate().map(|(i, line)| (i + 1, line.trim()));
        let lines: Vec<(usize, &str)> = lines.filter(|(_, line)| !line.is_empty()).collect();
        let (mut body, mut sources, mut wrong) = (Self::default(), Sources::new(), vec![]);
        let is_source = |line: &str| line.starts_with('[');
        for (at, line) in lines.iter().filter(|(_, line)| is_source(line)) {
            match source(line) {
                Ok((number, origin)) => {
                    sources.insert(number, body.sources.len());
                    body.sources.push(origin);
                }
                Err(why) => wrong.push(format!("Line {at}: {why}")),
            }
        }
        // A cut whose solid is wrong isn't wrong itself.
        let mut is_solid_wrong = false;
        for (at, line) in lines.iter().filter(|(_, line)| !is_source(line)) {
            let is_cut = line.starts_with("cut");
            let count = body.solids.len();
            let taken = body.take(line, &sources);
            if is_cut && is_solid_wrong && count == 0 {
                continue;
            }
            if !is_cut {
                is_solid_wrong = taken.is_err();
            }
            if let Err(why) = taken {
                wrong.push(format!("Line {at}: {why}"));
            }
        }
        match wrong.is_empty() {
            true => Ok(body),
            false => Err(wrong.join("\n")),
        }
    }

    /// Adds what one line says.
    fn take(&mut self, line: &str, sources: &Sources) -> Result<(), String> {
        let (first, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match first.trim_end_matches(':') {
            "differs" if rest.is_empty() => Err("Say why it differs from the footprint's drawing.".into()),
            "differs" => {
                self.differs = Some(rest.to_owned());
                Ok(())
            }
            "over" => {
                for word in rest.split([' ', ',']).filter(|word| !word.is_empty()) {
                    let edge = Edge::ALL.into_iter().find(|edge| edge.name() == word);
                    self.over
                        .push(edge.ok_or_else(|| format!("“{word}” isn't left, right, top or bottom."))?);
                }
                Ok(())
            }
            "total" => {
                self.total = Some(total(rest, sources)?);
                Ok(())
            }
            "pins" => {
                self.pins.push(pins(&Words::read(rest, sources)?)?);
                Ok(())
            }
            "cut" => {
                let (form, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                let words = Words::read(rest, sources)?;
                let cut = Cut {
                    shape: shape(form, &words)?,
                    rows: words.rows()?,
                };
                words.no_other_flag(|_| false)?;
                let last = self.solids.last_mut();
                last.ok_or("There's no solid above to cut.")?.cuts.push(cut);
                Ok(())
            }
            form => {
                let words = Words::read(rest, sources)?;
                let solid = Solid {
                    shape: shape(form, &words)?,
                    material: words.material()?,
                    rows: words.rows()?,
                    cuts: vec![],
                };
                words.no_other_flag(|flag| Material::of_name(flag).is_some())?;
                self.solids.push(solid);
                Ok(())
            }
        }
    }
}

/// A length in millimetres, such as -2.54, in nanometres.
pub fn number(text: &str) -> Result<ecad_model::Nm, String> {
    let plain = text.trim().trim_end_matches("mm").trim();
    let number: Option<f64> = plain.parse().ok();
    number
        .filter(|n| n.is_finite() && n.abs() < 1000.0)
        .map(mm)
        .ok_or_else(|| format!("“{text}” isn't a size in millimetres."))
}

/// "[1] G2RL datasheet, page 3".
fn source(line: &str) -> Result<(usize, Origin), String> {
    let (number, name) = line[1..]
        .split_once(']')
        .ok_or("A source starts with its number, such as “[1] G2RL datasheet, page 3”.")?;
    let number = number
        .trim()
        .parse()
        .map_err(|_| format!("“{number}” isn't the number of a source."))?;
    Ok((number, Origin::read(name.trim_start_matches([':', '=', ' ']))?))
}

fn total(text: &str, sources: &Sources) -> Result<([Size; 3], usize), String> {
    let (sizes, from) = text
        .split_once('[')
        .ok_or("The total has no source. End the line with its number, such as [1].")?;
    let from = listed(from.trim().trim_end_matches(']'), sources)?;
    let sizes: Vec<Size> = sizes.split(',').map(str::parse).collect::<Result<_, _>>()?;
    let sizes = <[Size; 3]>::try_from(sizes).map_err(|_| "The total is length,width,height, such as 29,12.7,15.7.")?;
    Ok((sizes, from))
}

fn listed(number: &str, sources: &Sources) -> Result<usize, String> {
    let found = number.trim().parse().ok().and_then(|n: usize| sources.get(&n));
    found
        .copied()
        .ok_or_else(|| format!("No line gives source [{number}]."))
}

/// A line taken apart: what follows each of the known words, and the words before them.
struct Words<'a> {
    flags: Vec<&'a str>,
    /// Each known word with its values, of which each may name a source.
    values: Vec<(&'a str, Vec<&'a str>)>,
    /// The source of the line.
    from: Option<usize>,
    sources: &'a Sources,
}

impl<'a> Words<'a> {
    fn read(text: &'a str, sources: &'a Sources) -> Result<Self, String> {
        let mut words = Self {
            flags: vec![],
            values: vec![],
            from: None,
            sources,
        };
        for word in text.split([' ', '\t', ',']).filter(|word| !word.is_empty()) {
            if let Some(number) = word.strip_prefix('[') {
                words.from = Some(listed(number.trim_end_matches(']'), sources)?);
            } else if WORDS.contains(&word) {
                words.values.push((word, vec![]));
            } else if let Some((_, values)) = words.values.last_mut() {
                values.push(word);
            } else {
                words.flags.push(word);
            }
        }
        Ok(words)
    }

    fn of(&self, name: &str) -> Option<&[&'a str]> {
        let found = self.values.iter().find(|(word, _)| *word == name);
        found.map(|(_, values)| &values[..])
    }

    /// The figures behind a word, without any when it isn't there.
    fn figures(&self, name: &str) -> Result<Vec<Figure>, String> {
        self.of(name)
            .unwrap_or_default()
            .iter()
            .map(|v| self.figure(v))
            .collect()
    }

    fn figure(&self, text: &str) -> Result<Figure, String> {
        let (size, from) = match text.split_once('[') {
            Some((size, from)) => (size, Some(listed(from.trim_end_matches(']'), self.sources)?)),
            None => (text, self.from),
        };
        let from = from.ok_or_else(|| format!("{size} has no source. End the line with its number, such as [1]."))?;
        Ok(Figure::new(number(size)?, from))
    }

    /// Exactly `N` figures behind a word that has to be there.
    fn all<const N: usize>(&self, name: &str, like: &str) -> Result<[Figure; N], String> {
        let figures = self.figures(name)?;
        <[Figure; N]>::try_from(figures).map_err(|_| format!("Write “{name} {like}”."))
    }

    /// One figure behind a word, or nothing when it isn't there.
    fn one(&self, name: &str) -> Result<Figure, String> {
        match self.of(name) {
            Some(_) => self.all::<1>(name, "0.5").map(|[figure]| figure),
            None => Ok(Figure::default()),
        }
    }

    /// The copies: "times 5 by 2,0,0", as often as there are directions.
    fn rows(&self) -> Result<Vec<Row>, String> {
        let wrong = || String::from("Write copies as “times 5 by 2,0,0”.");
        let rows = self.values.iter().filter(|(word, _)| *word == "times");
        rows.map(|(_, values)| {
            let [count, "by", x, y, z] = values[..] else {
                return Err(wrong());
            };
            Ok(Row {
                count: count.parse().map_err(|_| wrong())?,
                step: [self.figure(x)?, self.figure(y)?, self.figure(z)?],
            })
        })
        .collect()
    }

    fn material(&self) -> Result<Material, String> {
        let found = self.flags.iter().find_map(|flag| Material::of_name(flag));
        found.ok_or_else(|| {
            let names: Vec<&str> = Material::ALL.into_iter().map(Material::name).collect();
            format!("Name a colour: {}.", names.join(", "))
        })
    }

    /// Refuses a word that nothing has read, so that a slip doesn't pass unseen.
    fn no_other_flag(&self, is_known: impl Fn(&str) -> bool) -> Result<(), String> {
        match self.flags.iter().find(|flag| !is_known(flag)) {
            Some(flag) => Err(format!("“{flag}” has no meaning here.")),
            None => Ok(()),
        }
    }
}

fn shape(form: &str, words: &Words) -> Result<Shape, String> {
    let along = match words.of("along") {
        None => Axis::Z,
        Some(values) => {
            let found = Axis::ALL.into_iter().find(|axis| values == [axis.name()]);
            found.ok_or("Write “along x”, “along y” or “along z”.")?
        }
    };
    let mut size = [Figure::default(); 3];
    let form = match form {
        "box" | "cylinder" => {
            size = words.all("size", "5,3,2")?;
            if form == "box" { Form::Box } else { Form::Cylinder }
        }
        "outline" => {
            [size[along as usize]] = words.all("long", "2")?;
            let points = words.figures("points")?;
            let (pairs, rest) = points.as_chunks::<2>();
            if pairs.len() < 3 || !rest.is_empty() {
                return Err("An outline needs three corners or more, such as “points 0,0 5,0 5,3”.".into());
            }
            Form::Outline(pairs.to_vec())
        }
        other => {
            return Err(format!(
                "“{other}” isn't box, cylinder, outline, cut, pins, total, over or differs."
            ));
        }
    };
    Ok(Shape {
        form,
        along,
        at: words.all("at", "0,0,0")?,
        size,
        chamfer: words.one("chamfer")?,
        round: words.one("round")?,
        corners: words.one("corners")?,
    })
}

fn pins(words: &Words) -> Result<Pins, String> {
    let kind_of = |flag: &str| PinKind::ALL.into_iter().find(|kind| kind.name() == flag);
    let kind = words.flags.iter().find_map(|flag| kind_of(flag));
    let kind = kind.ok_or("Say what the pins are: straight, gull, j, flat or none.")?;
    words.no_other_flag(|flag| kind_of(flag).is_some() || Material::of_name(flag).is_some())?;
    Ok(Pins {
        kind,
        material: words.material().unwrap_or(Material::Metal),
        pads: words
            .of("pads")
            .unwrap_or_default()
            .iter()
            .map(|pad| pad.to_string())
            .collect(),
        size: words.figures("size")?,
        below: words.one("below")?,
        up: words.one("up")?,
        out: words.one("out")?,
        foot: words.one("foot")?,
        span: words.figures("span")?,
        from: words
            .from
            .ok_or("The pins have no source. End the line with its number, such as [1].")?,
    })
}
