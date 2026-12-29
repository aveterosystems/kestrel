//! The marks of what is wrong: in lists, and at its place on the board and on the sheets.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::{Point, Severity};
use ecad_render::{Flags, Mark, Tone};
use gpui::{Div, Styled, div, px};

use super::{
    Set,
    finding::{Finding, Place},
};
use crate::{drawings::DrawingId, theme::Theme, workspace::Workspace};

/// A disc for an error and a ring for a warning, so that nobody has to tell them apart by colour.
pub(crate) fn severity_mark(severity: Severity, theme: &Theme) -> Div {
    let mark = div().relative().flex_none().size(px(8.)).rounded(px(4.));
    match severity {
        Severity::Error => mark.bg(theme.err),
        Severity::Warning => mark.border_2().border_color(theme.warn),
        Severity::Excluded | Severity::Ignore => mark.bg(theme.ink3),
    }
}

/// Where the marks on the drawings are.
#[derive(Default)]
pub(crate) struct Marked {
    board: Arc<Flags>,
    /// By the use of a sheet.
    sheets: BTreeMap<usize, Arc<Flags>>,
}

impl Marked {
    /// Those that are accepted get none. Nor do warnings about libraries, which can be one for every part and would
    /// cover the whole drawing. They are in the lists.
    pub(super) fn new<'a>(findings: impl Iterator<Item = &'a Finding>) -> Self {
        let mut board = Flags::default();
        let mut sheets: BTreeMap<usize, Flags> = BTreeMap::new();
        for finding in findings {
            let (flags, at) = match finding.place {
                Place::Board { at, .. } => (&mut board, at),
                Place::Sheet { sheet, at } => (sheets.entry(sheet).or_default(), at),
            };
            match finding.severity {
                Severity::Error => flags.errors.push(at),
                Severity::Warning if finding.kind.is_about_library() => {}
                Severity::Warning => flags.warnings.push(at),
                Severity::Excluded | Severity::Ignore => {}
            }
        }
        Self {
            board: Arc::new(board),
            sheets: sheets
                .into_iter()
                .map(|(sheet, flags)| (sheet, Arc::new(flags)))
                .collect(),
        }
    }
}

impl Workspace {
    /// Where to mark what is wrong on a drawing, unless the user hid the marks. Those of a board that has changed since
    /// go until it is checked again, as a mark cannot say that it is old.
    pub(crate) fn flags_on(&self, drawing: DrawingId) -> Arc<Flags> {
        let marked = &self.checks.marked;
        let flags = match drawing {
            _ if !self.board_shows.extras.contains("marks") => None,
            DrawingId::Board if self.is_out_of_date(Set::Board) => None,
            // They would outshine the parts to place.
            DrawingId::Board if self.assembly.is_some() => None,
            DrawingId::Board => Some(&marked.board),
            // They would cover what is being drawn, which is not finished yet.
            DrawingId::Sheet if self.draws_on_sheet() || self.drafting.carried.is_some() => None,
            DrawingId::Sheet => marked.sheets.get(&self.sheet),
            DrawingId::Solid => None,
        };
        flags.cloned().unwrap_or_default()
    }

    /// The mark at the finding that is chosen, and the distance that is wrong.
    pub(crate) fn chosen_marks(&self, drawing: DrawingId) -> Vec<Mark> {
        let Some((chosen, finding)) = self
            .chosen_finding()
            .filter(|(chosen, _)| !self.is_out_of_date(chosen.set))
        else {
            return vec![];
        };
        let at = match (finding.place, drawing) {
            (Place::Board { at, .. }, DrawingId::Board) => at,
            (Place::Sheet { sheet, at }, DrawingId::Sheet) if sheet == self.sheet => at,
            _ => return vec![],
        };
        let Some(gap) = chosen.gap else {
            return vec![Mark::Spot(at)];
        };
        let middle = Point::new((gap.from.x + gap.to.x) / 2, (gap.from.y + gap.to.y) / 2);
        let [actual, _] = finding.figures(self.unit());
        vec![
            Mark::Gap(gap.from, gap.to, Tone::Error),
            Mark::Words(middle, actual.into()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use ecad_check::drc;

    use super::*;
    use crate::checks::finding::Kind;

    #[test]
    fn warnings_about_libraries_are_not_marked_but_errors_are() {
        let found = |kind, severity| Finding {
            kind: Kind::Board(kind),
            severity,
            text: String::new(),
            between: vec![],
            items: vec![],
            symbols: vec![],
            nets: vec![],
            place: Place::Board {
                at: Point::default(),
                layer: None,
            },
            found: None,
            wanted: None,
            rule: None,
            accepted: None,
            on_sheet: None,
        };
        let all = [
            found(drc::Kind::LibraryMissing, Severity::Warning),
            found(drc::Kind::SymbolMismatch, Severity::Warning),
            found(drc::Kind::LibraryMismatch, Severity::Error),
        ];
        let marked = Marked::new(all.iter());
        assert_eq!((marked.board.errors.len(), marked.board.warnings.len()), (1, 1));
    }
}
