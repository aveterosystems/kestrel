//! Sizes of paper.
//!
//! Ported from KiCad's common/page_info.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::fmt;

use ecad_model::*;

/// A size that has a name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaperSize {
    /// The word for it in files.
    pub word: &'static str,
    pub name: &'static str,
    /// Lying down, in millimetres.
    width: f64,
    height: f64,
}

const INCH: f64 = 25.4;

/// The sizes KiCad knows, in its order.
pub const PAPER_SIZES: [PaperSize; 15] = [
    size("A5", "A5", 210.0, 148.0),
    size("A4", "A4", 297.0, 210.0),
    size("A3", "A3", 420.0, 297.0),
    size("A2", "A2", 594.0, 420.0),
    size("A1", "A1", 841.0, 594.0),
    size("A0", "A0", 1189.0, 841.0),
    size("A", "ANSI A", 11.0 * INCH, 8.5 * INCH),
    size("B", "ANSI B", 17.0 * INCH, 11.0 * INCH),
    size("C", "ANSI C", 22.0 * INCH, 17.0 * INCH),
    size("D", "ANSI D", 34.0 * INCH, 22.0 * INCH),
    size("E", "ANSI E", 44.0 * INCH, 34.0 * INCH),
    size("USLetter", "US Letter", 11.0 * INCH, 8.5 * INCH),
    size("USLegal", "US Legal", 14.0 * INCH, 8.5 * INCH),
    size("USLedger", "US Ledger", 17.0 * INCH, 11.0 * INCH),
    size("GERBER", "Gerber", 32.0 * INCH, 32.0 * INCH),
];

const fn size(word: &'static str, name: &'static str, width: f64, height: f64) -> PaperSize {
    PaperSize {
        word,
        name,
        width,
        height,
    }
}

/// The page something is drawn on. In a file it is a text such as `A4`, `A4 portrait` or `User 200 100`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paper {
    Named { size: PaperSize, portrait: bool },
    Custom { width: Nm, height: Nm },
}

impl Paper {
    /// Reads what a file says. A size nobody knows is an A4, as in KiCad.
    pub fn read(text: &str) -> Self {
        let mut words = text.split_whitespace();
        let word = words.next().unwrap_or("");
        if word == "User" {
            let mut side = |usual: f64| {
                let said = words.next().and_then(|w| w.parse::<f64>().ok());
                mm(said.filter(|w| w.is_finite()).unwrap_or(usual).clamp(1.0, 5000.0))
            };
            let (width, height) = (side(297.0), side(210.0));
            return Self::Custom { width, height };
        }
        let known = PAPER_SIZES.into_iter().find(|size| size.word == word);
        Self::Named {
            size: known.unwrap_or(PAPER_SIZES[1]),
            portrait: words.next() == Some("portrait"),
        }
    }

    /// Width and height.
    pub fn size(self) -> (Nm, Nm) {
        match self {
            Self::Named { size, portrait: false } => (mm(size.width), mm(size.height)),
            Self::Named { size, portrait: true } => (mm(size.height), mm(size.width)),
            Self::Custom { width, height } => (width, height),
        }
    }

    /// Whether it is higher than wide.
    pub fn is_portrait(self) -> bool {
        let (width, height) = self.size();
        width < height
    }

    /// The same page standing up or lying down.
    pub fn turned(self, portrait: bool) -> Self {
        match self {
            Self::Named { size, .. } => Self::Named { size, portrait },
            Self::Custom { width, height } if portrait != self.is_portrait() => Self::Custom {
                width: height,
                height: width,
            },
            custom => custom,
        }
    }
}

/// As a file has it.
impl fmt::Display for Paper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named { size, portrait } => write!(f, "{}{}", size.word, if *portrait { " portrait" } else { "" }),
            Self::Custom { width, height } => write!(f, "User {} {}", *width as f64 / 1e6, *height as f64 / 1e6),
        }
    }
}

/// Width and height of a page such as `A4`, `A4 portrait` or `User 200 100`.
pub fn paper(text: &str) -> (Nm, Nm) {
    Paper::read(text).size()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_has_the_size_its_name_says() {
        assert_eq!(paper("A4"), (mm(297.0), mm(210.0)));
        assert_eq!(paper("A3 portrait"), (mm(297.0), mm(420.0)));
        assert_eq!(paper("USLetter"), (mm(279.4), mm(215.9)));
        assert_eq!(paper("User 200.5 100"), (mm(200.5), mm(100.0)));
        assert_eq!(paper("User x 1e99"), (mm(297.0), mm(5000.0)));
        assert_eq!(paper("nonsense"), paper("A4"));
    }

    #[test]
    fn a_page_is_written_as_it_was_read() {
        for text in ["A4", "A3 portrait", "USLegal", "User 200.5 100", "User 100 200.0254"] {
            assert_eq!(Paper::read(text).to_string(), text);
        }
    }

    #[test]
    fn a_page_is_turned() {
        let turned = |text: &str, portrait| Paper::read(text).turned(portrait).to_string();
        assert_eq!(turned("A4", true), "A4 portrait");
        assert_eq!(turned("A4 portrait", false), "A4");
        assert_eq!(turned("User 200 100", true), "User 100 200");
        assert_eq!(turned("User 200 100", false), "User 200 100");
    }
}
