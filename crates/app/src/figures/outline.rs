//! Reading lines and shapes that are written as SVG paths, of which the drawings use moves, lines, curves and arcs.

/// One step of an outline, to a place on the field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    Move(f32, f32),
    Line(f32, f32),
    /// Two handles and the end.
    Curve([f32; 6]),
    /// The radius, whether it is the long way round, whether it turns with the clock, and the end.
    Arc {
        radius: f32,
        long: bool,
        clockwise: bool,
        to: (f32, f32),
    },
    Close,
}

/// The steps of a path, as far as it can be read.
pub(super) fn steps(path: &str) -> Vec<Step> {
    read(path).0
}

/// Whether all of a path can be read.
#[cfg(test)]
pub(super) fn is_whole(path: &str) -> bool {
    read(path).1.is_empty()
}

/// The steps, and what is left after them.
fn read(path: &str) -> (Vec<Step>, &str) {
    let mut reader = Reader {
        rest: path,
        at: (0., 0.),
        start: (0., 0.),
    };
    let mut steps = vec![];
    while let Some(letter) = reader.letter() {
        // One letter may stand for several steps of its kind.
        loop {
            let Some(step) = reader.step(letter) else {
                return (steps, reader.rest);
            };
            steps.push(step);
            if step == Step::Close || !reader.has_figure() {
                break;
            }
        }
    }
    (steps, reader.rest)
}

#[cfg(test)]
impl Step {
    pub(super) fn is_finite(&self) -> bool {
        let (figures, to) = match *self {
            Self::Move(x, y) | Self::Line(x, y) => (vec![], (x, y)),
            Self::Curve([ax, ay, bx, by, x, y]) => (vec![ax, ay, bx, by], (x, y)),
            Self::Arc { radius, to, .. } => (vec![radius], to),
            Self::Close => return true,
        };
        figures.iter().chain([&to.0, &to.1]).all(|figure| figure.is_finite())
    }
}

struct Reader<'a> {
    rest: &'a str,
    at: (f32, f32),
    start: (f32, f32),
}

impl Reader<'_> {
    fn letter(&mut self) -> Option<char> {
        self.skip();
        let letter = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[1..];
        Some(letter)
    }

    fn skip(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', ',']);
    }

    fn has_figure(&mut self) -> bool {
        self.skip();
        self.rest.starts_with(|c: char| c.is_ascii_digit() || "-.".contains(c))
    }

    fn figure(&mut self) -> Option<f32> {
        self.skip();
        let is_part = |(i, c): &(usize, char)| c.is_ascii_digit() || *c == '.' || (*c == '-' && *i == 0);
        let long = self.rest.char_indices().take_while(is_part).count();
        let (figure, rest) = self.rest.split_at(long);
        self.rest = rest;
        figure.parse().ok()
    }

    /// A place, which small letters count from where the last step ended.
    fn place(&mut self, letter: char) -> Option<(f32, f32)> {
        let (x, y) = (self.figure()?, self.figure()?);
        Some(match letter.is_ascii_lowercase() {
            true => (self.at.0 + x, self.at.1 + y),
            false => (x, y),
        })
    }

    fn step(&mut self, letter: char) -> Option<Step> {
        let from = match letter.is_ascii_lowercase() {
            true => self.at,
            false => (0., 0.),
        };
        let step = match letter.to_ascii_uppercase() {
            'M' => {
                self.at = self.place(letter)?;
                self.start = self.at;
                Step::Move(self.at.0, self.at.1)
            }
            'L' => {
                self.at = self.place(letter)?;
                Step::Line(self.at.0, self.at.1)
            }
            'H' => {
                self.at.0 = from.0 + self.figure()?;
                Step::Line(self.at.0, self.at.1)
            }
            'V' => {
                self.at.1 = from.1 + self.figure()?;
                Step::Line(self.at.0, self.at.1)
            }
            'Q' => {
                let (start, handle, end) = (self.at, self.place(letter)?, self.place(letter)?);
                self.at = end;
                // The same curve with two handles.
                let part = |from: f32, to: f32| from + (to - from) * 2. / 3.;
                Step::Curve([
                    part(start.0, handle.0),
                    part(start.1, handle.1),
                    part(end.0, handle.0),
                    part(end.1, handle.1),
                    end.0,
                    end.1,
                ])
            }
            'C' => {
                let (a, b, end) = (self.place(letter)?, self.place(letter)?, self.place(letter)?);
                self.at = end;
                Step::Curve([a.0, a.1, b.0, b.1, end.0, end.1])
            }
            'A' => {
                let [radius, _, _, long, clockwise] = [(); 5].map(|()| self.figure());
                let to = self.place(letter)?;
                self.at = to;
                Step::Arc {
                    radius: radius?,
                    long: long? != 0.,
                    clockwise: clockwise? != 0.,
                    to,
                }
            }
            'Z' => {
                self.at = self.start;
                Step::Close
            }
            _ => return None,
        };
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use super::{Step::*, steps};

    #[test]
    fn paths_are_read_as_svg_has_them() {
        assert_eq!(
            steps("M10 20h5v-5H0Vl1 1"),
            [Move(10., 20.), Line(15., 20.), Line(15., 15.), Line(0., 15.)],
            "it stops at what it can't read"
        );
        assert_eq!(
            steps("M1,2 3 4l1-1z l1 0"),
            [Move(1., 2.), Move(3., 4.), Line(4., 3.), Close, Line(4., 4.)]
        );
        assert_eq!(
            steps("M0 0q3 3 6 0a30 30 0 0 1 30 30"),
            [
                Move(0., 0.),
                Curve([2., 2., 4., 2., 6., 0.]),
                Arc {
                    radius: 30.,
                    long: false,
                    clockwise: true,
                    to: (36., 30.)
                }
            ]
        );
        assert!(steps("").is_empty() && steps("x").is_empty());
    }
}
