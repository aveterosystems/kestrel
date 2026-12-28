//! The figures and words of a body that are typed by hand. A size that is typed is from the source of its solid, which
//! is the user until another is given.

use ecad_model::Nm;

use super::{Body, Figure, Form, Origin, Part, Row, lines};
use crate::footprint::Size;

/// A length of a part of a body. Axes and directions count from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Length {
    At(usize),
    Size(usize),
    Chamfer,
    Round,
    Corners,
    /// From one copy to the next, by the direction of the copies and the axis.
    Step(usize, usize),
    /// Of pins, in the order that their kind has.
    PinSize(usize),
    Below,
    Up,
    Out,
    Foot,
    Span(usize),
}

/// Something of a part that is given in words or numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Word {
    /// The corners of an outline in millimetres, such as "0,0 5,0 5,3".
    Points,
    /// How many copies there are in a direction.
    Copies(usize),
    /// The numbers of the pads that pins are for, or nothing for all others.
    Pads,
    /// Where the sizes are from.
    Source,
}

/// Something of the body as a whole that is given in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Whole {
    /// The greatest size along an axis in millimetres, with its range if it has one.
    Total(usize),
    Source,
    /// Why it isn't as the footprint draws it.
    Differs,
}

/// The directions that copies can go in.
pub const DIRECTIONS: usize = 2;

const GONE: &str = "That isn't there any more.";

impl Body {
    /// A length, if the part has it. Those that are only there when they are wanted are 0.
    pub fn length(&self, part: Part, length: Length) -> Option<Nm> {
        if let Part::Pins(n) = part {
            let pins = self.pins.get(n)?;
            return match length {
                Length::PinSize(n) => Some(pins.size.get(n)?.is),
                Length::Span(n) => Some(pins.span.get(n).map_or(0, |span| span.is)),
                Length::Below => Some(pins.below.is),
                Length::Up => Some(pins.up.is),
                Length::Out => Some(pins.out.is),
                Length::Foot => Some(pins.foot.is),
                _ => None,
            };
        }
        let shape = self.shape(part)?;
        match length {
            Length::At(axis) => Some(shape.at.get(axis)?.is),
            Length::Size(axis) => Some(shape.size.get(axis)?.is),
            Length::Chamfer => Some(shape.chamfer.is),
            Length::Round => Some(shape.round.is),
            Length::Corners => Some(shape.corners.is),
            Length::Step(row, axis) => Some(self.rows(part).get(row)?.step.get(axis)?.is),
            _ => None,
        }
    }

    /// Whether anything can have this length isn't looked at until it is built.
    pub fn set_length(&mut self, part: Part, length: Length, to: Nm) -> Result<(), String> {
        let figure = Figure::new(to, self.from(part));
        let place = match (part, length) {
            (Part::Pins(n), length) => {
                let pins = self.pins.get_mut(n).ok_or(GONE)?;
                match length {
                    // A round pin gets a second size, and a pin with two sizes a span, when that is typed.
                    Length::PinSize(n) => grown(&mut pins.size, n),
                    Length::Span(n) => grown(&mut pins.span, n),
                    Length::Below => Some(&mut pins.below),
                    Length::Up => Some(&mut pins.up),
                    Length::Out => Some(&mut pins.out),
                    Length::Foot => Some(&mut pins.foot),
                    _ => None,
                }
            }
            (_, Length::Step(row, axis)) => {
                let row = self.rows_mut(part).and_then(|rows| rows.get_mut(row));
                row.and_then(|row| row.step.get_mut(axis))
            }
            _ => self.shape_mut(part).and_then(|shape| match length {
                Length::At(axis) => shape.at.get_mut(axis),
                Length::Size(axis) => shape.size.get_mut(axis),
                Length::Chamfer => Some(&mut shape.chamfer),
                Length::Round => Some(&mut shape.round),
                Length::Corners => Some(&mut shape.corners),
                _ => None,
            }),
        };
        *place.ok_or(GONE)? = figure;
        self.tidy();
        Ok(())
    }

    pub fn word(&self, part: Part, word: Word) -> Option<String> {
        match (part, word) {
            (_, Word::Source) => Some(self.sources.get(self.from(part))?.to_string()),
            (Part::Pins(n), Word::Pads) => Some(self.pins.get(n)?.pads.join(" ")),
            (Part::Pins(_), _) | (_, Word::Pads) => None,
            (_, Word::Copies(row)) => Some(self.rows(part).get(row).map_or(1, |row| row.count).to_string()),
            (_, Word::Points) => {
                let Form::Outline(points) = &self.shape(part)?.form else {
                    return None;
                };
                let points = points.iter().map(|[x, y]| format!("{},{}", x.mm(), y.mm()));
                Some(points.collect::<Vec<_>>().join("  "))
            }
        }
    }

    pub fn set_word(&mut self, part: Part, word: Word, to: &str) -> Result<(), String> {
        let from = self.from(part);
        match word {
            Word::Source => {
                let source = self.source(Origin::read(to)?);
                self.set_source(part, source);
            }
            Word::Pads => {
                let Part::Pins(n) = part else { return Err(GONE.into()) };
                let pads = to.split([' ', ',']).filter(|pad| !pad.is_empty());
                self.pins.get_mut(n).ok_or(GONE)?.pads = pads.map(str::to_owned).collect();
            }
            Word::Points => {
                let points = points(to, from)?;
                let shape = self.shape_mut(part).ok_or(GONE)?;
                shape.form = Form::Outline(points);
            }
            Word::Copies(row) => {
                let count = to.trim().parse().ok().filter(|count| (1..=100).contains(count));
                let count: usize = count.ok_or("Enter a whole number from 1 to 100.")?;
                let rows = self.rows_mut(part).ok_or(GONE)?;
                match rows.get_mut(row) {
                    Some(_) if count == 1 => drop(rows.remove(row)),
                    Some(row) => row.count = count,
                    None if count == 1 => {}
                    None => {
                        let mut step = [Figure::new(0, from); 3];
                        step[rows.len().min(1)].is = 2_540_000;
                        rows.push(Row { count, step });
                    }
                }
            }
        }
        self.tidy();
        Ok(())
    }

    pub fn whole(&self, word: Whole) -> String {
        let total = self.total.as_ref();
        match word {
            Whole::Total(axis) => total.map_or(String::new(), |(sizes, _)| sizes[axis.min(2)].to_string()),
            Whole::Source => total.map_or(String::new(), |(_, from)| self.sources[*from].to_string()),
            Whole::Differs => self.differs.clone().unwrap_or_default(),
        }
    }

    pub fn set_whole(&mut self, word: Whole, to: &str) -> Result<(), String> {
        match word {
            Whole::Differs => self.differs = Some(to.trim().to_owned()).filter(|why| !why.is_empty()),
            Whole::Source => {
                let from = self.source(Origin::read(to)?);
                self.total.as_mut().ok_or("Give the total sizes first.")?.1 = from;
            }
            Whole::Total(_) if to.trim().is_empty() => self.total = None,
            Whole::Total(axis) => {
                let size: Size = to.parse()?;
                let from = self.source(Origin::User);
                // The others are what is typed next.
                let (sizes, _) = self.total.get_or_insert(([size; 3], from));
                sizes[axis.min(2)] = size;
            }
        }
        self.tidy();
        Ok(())
    }
}

/// A place in a list, which gets as long as that needs. `None` when the one before it isn't there.
fn grown(all: &mut Vec<Figure>, at: usize) -> Option<&mut Figure> {
    if at == all.len() {
        all.push(Figure::default());
    }
    all.get_mut(at)
}

fn points(text: &str, from: usize) -> Result<Vec<[Figure; 2]>, String> {
    let numbers = text.split([' ', ',', ';']).filter(|word| !word.is_empty());
    let numbers: Vec<Nm> = numbers.map(lines::number).collect::<Result<_, _>>()?;
    let (pairs, rest) = numbers.as_chunks::<2>();
    match pairs.len() >= 3 && rest.is_empty() {
        true => Ok(pairs.iter().map(|pair| pair.map(|is| Figure::new(is, from))).collect()),
        false => Err("Enter three corners or more, such as 0,0 5,0 5,3.".into()),
    }
}
