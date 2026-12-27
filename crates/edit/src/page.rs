//! What a page says about itself: how large it is, and its title block. A board has one, and so has each sheet.

use std::sync::Arc;

use ecad_model::{MM, Nm, Title};
use ecad_nets::Paper;

/// The name of the step, on a board and on sheets.
pub(crate) const NAME: &str = "Change title block";

/// KiCad takes no page below this, nor above what it takes in each of its editors.
const SMALLEST: Nm = 25_400_000;
const LARGEST_OF_BOARD: Nm = 1_219_200_000;
const LARGEST_OF_SHEET: Nm = 3_048 * MM;

/// A line of the title block. Comments count from 1 to 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TitleLine {
    Title,
    Revision,
    Date,
    Company,
    Comment(u8),
}

impl TitleLine {
    /// How many comments there are at most.
    pub const COMMENTS: u8 = 9;

    /// What it says.
    pub fn of(self, title: &Title) -> &str {
        match self {
            Self::Title => &title.title,
            Self::Revision => &title.revision,
            Self::Date => &title.date,
            Self::Company => &title.company,
            Self::Comment(n) => {
                let place = usize::from(n).checked_sub(1);
                place.and_then(|n| title.comments.get(n)).map_or("", |line| line)
            }
        }
    }
}

/// One thing about a page, and what it becomes.
#[derive(Clone, Debug, PartialEq)]
pub enum PageSetting {
    Paper(Paper),
    Line(TitleLine, Arc<str>),
}

impl PageSetting {
    pub(crate) fn put_on_board(&self, title: &mut Title) -> Result<(), &'static str> {
        self.put(title, LARGEST_OF_BOARD, "A page is 25.4 to 1219.2 mm on each side.")
    }

    pub(crate) fn put_on_sheet(&self, title: &mut Title) -> Result<(), &'static str> {
        self.put(title, LARGEST_OF_SHEET, "A page is 25.4 to 3048 mm on each side.")
    }

    fn put(&self, title: &mut Title, largest: Nm, why_not: &'static str) -> Result<(), &'static str> {
        match self {
            Self::Paper(paper) => {
                let (width, height) = paper.size();
                let fits = |side| (SMALLEST..=largest).contains(&side);
                if !fits(width) || !fits(height) {
                    return Err(why_not);
                }
                title.paper = paper.to_string().into();
            }
            Self::Line(TitleLine::Title, to) => title.title = to.clone(),
            Self::Line(TitleLine::Revision, to) => title.revision = to.clone(),
            Self::Line(TitleLine::Date, to) => title.date = to.clone(),
            Self::Line(TitleLine::Company, to) => title.company = to.clone(),
            Self::Line(TitleLine::Comment(n @ 1..=TitleLine::COMMENTS), to) => {
                let n = usize::from(*n);
                title.comments.resize(title.comments.len().max(n), "".into());
                title.comments[n - 1] = to.clone();
                // Files leave out those that say nothing.
                while title.comments.last().is_some_and(|line| line.is_empty()) {
                    title.comments.pop();
                }
            }
            Self::Line(TitleLine::Comment(_), _) => return Err("A title block has nine comments."),
        }
        Ok(())
    }
}

/// Whether a text says something of the title block.
// shortcut: a variable of the project that names one of these is not seen, look those up once a board needs it
pub(crate) fn names_title(text: &str) -> bool {
    let names = [
        "${TITLE}",
        "${REVISION}",
        "${ISSUE_DATE}",
        "${COMPANY}",
        "${PAPER}",
        "${COMMENT",
    ];
    names.iter().any(|name| text.contains(name))
}
