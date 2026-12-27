//! A size with its tolerance, as datasheets write it.

use std::{fmt, str::FromStr};

use ecad_model::{Nm, mm, to_mm};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A size, and the least and the most it can be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub least: Nm,
    pub usual: Nm,
    pub most: Nm,
}

impl Size {
    /// A size without a tolerance.
    pub fn exactly(length: Nm) -> Self {
        Self {
            least: length,
            usual: length,
            most: length,
        }
    }

    pub fn between(least: Nm, most: Nm) -> Self {
        Self {
            least,
            usual: (least + most) / 2,
            most,
        }
    }

    /// In millimetres.
    pub(super) fn usual_mm(self) -> f64 {
        to_mm(self.usual)
    }
}

impl FromStr for Size {
    type Err = String;

    /// Reads millimetres: `0.4`, `0.35-0.45`, `0.35..0.45`, `0.3/0.4/0.5` for least, usual and most, `0.4±0.05`,
    /// `0.4+/-0.05` and `0.4+0.1-0.05`.
    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("Couldn't read the size “{text}”. Write 0.4, 0.35-0.45, 0.3/0.4/0.5 or 0.4±0.05.");
        let plain: String = text.to_lowercase().replace("mm", "").split_whitespace().collect();
        let plain = plain
            .replace("+/-", "±")
            .replace("...", "..")
            .replace(['–', '−'], "-")
            .replace(',', ".");
        let number = |text: &str| -> Result<f64, String> {
            text.parse()
                .ok()
                .filter(|n: &f64| n.is_finite() && n.abs() < 1000.)
                .ok_or_else(wrong)
        };
        let numbers = |parts: Vec<&str>| parts.into_iter().map(number).collect::<Result<Vec<_>, _>>();
        let from = |least: f64, usual: f64, most: f64| Self {
            least: mm(least),
            usual: mm(usual),
            most: mm(most),
        };
        let size = if let Some((usual, by)) = plain.split_once('±') {
            let (usual, by) = (number(usual)?, number(by)?);
            from(usual - by, usual, usual + by)
        } else if let Some((usual, rest)) = plain.split_once('+') {
            let (over, under) = rest.split_once('-').ok_or_else(wrong)?;
            let (usual, over, under) = (number(usual)?, number(over)?, number(under)?);
            from(usual - under, usual, usual + over)
        } else {
            let parts = match (plain.contains(".."), plain.contains('/')) {
                (true, _) => plain.split("..").collect(),
                (_, true) => plain.split('/').collect(),
                _ => plain.split('-').collect(),
            };
            match numbers(parts)?[..] {
                [only] => from(only, only, only),
                [least, most] => from(least, (least + most) / 2., most),
                [least, usual, most] => from(least, usual, most),
                _ => return Err(wrong()),
            }
        };
        match size.least >= 0 && size.least <= size.usual && size.usual <= size.most {
            true => Ok(size),
            false => Err(format!("The size “{text}” is out of order. The least comes first.")),
        }
    }
}

impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [least, usual, most] = [self.least, self.usual, self.most].map(to_mm);
        if self.least == self.most {
            write!(f, "{usual}")
        } else if (self.least + self.most) / 2 == self.usual {
            write!(f, "{least}-{most}")
        } else {
            write!(f, "{least}/{usual}/{most}")
        }
    }
}

impl Serialize for Size {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Size {
    /// Takes a number as well as a text.
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Written::deserialize(from)?.size().map_err(serde::de::Error::custom)
    }
}

/// A size as it is written, so that one that can't be read gives the reason and not just that nothing fits.
#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Number(f64),
    Text(String),
}

impl Written {
    fn size(self) -> Result<Size, String> {
        match self {
            Self::Number(number) => number.to_string().parse(),
            Self::Text(text) => text.parse(),
        }
    }
}

/// Takes one size as well as a list.
pub(super) fn one_or_two<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Size>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Sizes {
        Several(Vec<Written>),
        One(Written),
    }
    let all = match Sizes::deserialize(from)? {
        Sizes::Several(all) => all,
        Sizes::One(one) => vec![one],
    };
    let sizes = all.into_iter().map(Written::size).collect::<Result<_, _>>();
    sizes.map_err(serde::de::Error::custom)
}
