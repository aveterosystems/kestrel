//! Reading what is typed for a length or an angle: figures, units and sums such as `2.54*3` or `1in/2 + 10mil`.

use ecad_model::Nm;

use crate::settings::Unit;

/// How deep brackets may go.
const DEEP: usize = 32;

/// Reads a length. Figures without a unit are in `unit`.
pub(crate) fn length(typed: &str, unit: Unit) -> Result<Nm, &'static str> {
    length_in(typed, if unit == Unit::Mm { 1e6 } else { 25_400. })
}

/// Reads the thickness of a sheet. Figures without a unit are in micrometres, or in mil if that is `unit`.
pub(crate) fn thickness(typed: &str, unit: Unit) -> Result<Nm, &'static str> {
    length_in(typed, if unit == Unit::Mm { 1e3 } else { 25_400. })
}

/// Reads a number that has no unit.
pub(crate) fn plain(typed: &str) -> Result<f64, &'static str> {
    let found = read(typed, 1., false).filter(|found| !found.is_length);
    Ok(found.ok_or("That is not a number.")?.value)
}

/// Figures without a unit have `of` nanometres each.
fn length_in(typed: &str, of: f64) -> Result<Nm, &'static str> {
    let found = read(typed, of, false).ok_or("That is not a length.")?;
    let nm = if found.is_length { found.value } else { found.value * of };
    // Far beyond any board, and well within what fits in a whole number.
    if nm.abs() > 1e12 {
        return Err("That is too far for a board.");
    }
    Ok(nm.round() as Nm)
}

/// Reads an angle in degrees, and brings it within one turn.
pub(super) fn angle(typed: &str) -> Result<f64, &'static str> {
    let found = read(typed, 1., true).ok_or("That is not an angle.")?;
    Ok(found.value.rem_euclid(360.))
}

/// A figure, which is a length in nanometres once it has had a unit.
#[derive(Clone, Copy)]
struct Figure {
    value: f64,
    is_length: bool,
}

struct Reader<'a> {
    rest: &'a str,
    /// Nanometres in a figure without a unit, where one is added to a length.
    usual: f64,
    degrees: bool,
    deep: usize,
}

fn read(typed: &str, usual: f64, degrees: bool) -> Option<Figure> {
    let mut reader = Reader {
        rest: typed,
        usual,
        degrees,
        deep: 0,
    };
    let found = reader.sum()?;
    (reader.rest.trim().is_empty() && found.value.is_finite()).then_some(found)
}

impl Reader<'_> {
    /// Takes one of these signs if it is next.
    fn sign(&mut self, wanted: &[char]) -> Option<char> {
        self.rest = self.rest.trim_start();
        let next = self.rest.chars().next().filter(|c| wanted.contains(c))?;
        self.rest = &self.rest[next.len_utf8()..];
        Some(next)
    }

    fn sum(&mut self) -> Option<Figure> {
        let mut all = self.product()?;
        while let Some(sign) = self.sign(&['+', '-', '−']) {
            let next = self.product()?;
            let is_length = all.is_length || next.is_length;
            let of = |f: Figure| {
                if is_length && !f.is_length {
                    f.value * self.usual
                } else {
                    f.value
                }
            };
            let (a, b) = (of(all), of(next));
            let value = if sign == '+' { a + b } else { a - b };
            all = Figure { value, is_length };
        }
        Some(all)
    }

    fn product(&mut self) -> Option<Figure> {
        let mut all = self.figure()?;
        while let Some(sign) = self.sign(&['*', '×', '/', '÷']) {
            let next = self.figure()?;
            let times = matches!(sign, '*' | '×');
            if next.is_length && (all.is_length || !times) {
                return None;
            }
            all = Figure {
                value: if times {
                    all.value * next.value
                } else {
                    all.value / next.value
                },
                is_length: all.is_length || next.is_length,
            };
        }
        Some(all)
    }

    fn figure(&mut self) -> Option<Figure> {
        self.deep += 1;
        if self.deep > DEEP {
            return None;
        }
        let found = if self.sign(&['-', '−']).is_some() {
            let f = self.figure()?;
            Figure { value: -f.value, ..f }
        } else if self.sign(&['(']).is_some() {
            let f = self.sum()?;
            self.sign(&[')'])?;
            f
        } else {
            self.number()?
        };
        self.deep -= 1;
        Some(found)
    }

    fn number(&mut self) -> Option<Figure> {
        let ends = |c: char| !c.is_ascii_digit() && c != '.' && c != ',';
        let end = self.rest.find(ends).unwrap_or(self.rest.len());
        // A comma is how much of the world writes the point.
        let value: f64 = self.rest[..end].replace(',', ".").parse().ok()?;
        self.rest = self.rest[end..].trim_start();
        let end = self.rest.find(|c: char| !c.is_alphabetic() && !matches!(c, '"' | '°'));
        let (unit, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
        self.rest = rest;
        let nanometres = match unit {
            "" => None,
            "°" | "deg" if self.degrees => None,
            _ if self.degrees => return None,
            _ => Some(match unit.to_lowercase().as_str() {
                "mm" => 1e6,
                "cm" => 1e7,
                "um" | "µm" | "μm" => 1e3,
                "mil" | "mils" | "thou" => 25_400.,
                "in" | "inch" | "\"" => 25_400_000.,
                _ => return None,
            }),
        };
        Some(Figure {
            value: value * nanometres.unwrap_or(1.),
            is_length: nanometres.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_take_units_and_sums() {
        let mm = |s| length(s, Unit::Mm).ok();
        assert_eq!(mm("2.54*3"), Some(7_620_000));
        assert_eq!(mm(" 1,5 "), Some(1_500_000));
        assert_eq!(mm("-0.1"), Some(-100_000));
        assert_eq!(mm("1in/2"), Some(12_700_000));
        assert_eq!(mm("10mil + 1"), Some(1_254_000));
        assert_eq!(mm("2*(1 + 10mil) - 0.5mm"), Some(2_008_000));
        assert_eq!(mm("35 µm"), Some(35_000));
        assert_eq!(mm("10-2-3"), Some(5_000_000));
        assert_eq!(length("10", Unit::Mil), Ok(254_000));
        assert_eq!(length("10mm", Unit::Mil), Ok(10_000_000));
        for wrong in [
            "", "abc", "1..2", "1+", "2)", "(2", "1mm*1mm", "1/2mm", "1/0", "3 apples", "1 2", "90°",
        ] {
            assert!(mm(wrong).is_none(), "{wrong}");
        }
        assert!(length("1e99", Unit::Mm).is_err() && length("9999999999", Unit::Mm).is_err());
        assert!(["(", "-"].iter().all(|s| length(&s.repeat(100_000), Unit::Mm).is_err()));
    }

    #[test]
    fn angles_stay_within_a_turn() {
        assert_eq!(angle("45+45"), Ok(90.));
        assert_eq!(angle("-90°"), Ok(270.));
        assert_eq!(angle("360"), Ok(0.));
        assert!(angle("90mm").is_err() && angle("").is_err());
    }
}
