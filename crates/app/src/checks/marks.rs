//! The marks of what is wrong: in lists, and at its place on the board and on the sheets. What it is wrong with is
//! striped on the board.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use ecad_check::drc;
use ecad_model::Severity;
use ecad_nets::Item as Drawn;
use ecad_render::{Fault, Flags, Item, Mark, SheetFault, Tone};
use gpui::{Div, Styled, div, px};

use super::{
    Set,
    choose::Chosen,
    finding::{Finding, Kind, Place},
};
use crate::{drawings::DrawingId, routing::drawn, theme::Theme, workspace::Workspace};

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
    /// What is wrong there.
    faults: Arc<Vec<Fault>>,
    /// By the use of a sheet.
    sheets: BTreeMap<usize, Arc<Flags>>,
    /// What has a line under it there.
    sheet_faults: BTreeMap<usize, Arc<Vec<SheetFault>>>,
}

impl Marked {
    /// Those that are accepted get none. Nor do warnings about libraries, which can be one for every part and would
    /// cover the whole drawing. They are in the lists.
    pub(super) fn new<'a>(findings: impl Iterator<Item = &'a Finding>) -> Self {
        let mut board = Flags::default();
        let mut faults: HashMap<Item, bool> = HashMap::new();
        let mut sheets: BTreeMap<usize, Flags> = BTreeMap::new();
        let mut sheet_faults: BTreeMap<usize, Vec<SheetFault>> = BTreeMap::new();
        for finding in findings {
            let is_error = match finding.severity {
                Severity::Error => true,
                Severity::Warning if !finding.kind.is_about_library() => false,
                _ => continue,
            };
            let striped = to_stripe(finding);
            for &item in &striped {
                *faults.entry(item).or_default() |= is_error;
            }
            let lined = to_line(finding, is_error);
            let is_shown = !striped.is_empty() || !lined.is_empty();
            let (flags, at) = match finding.place {
                Place::Board { at, .. } => (&mut board, at),
                Place::Sheet { sheet, at } => {
                    add_faults(sheet_faults.entry(sheet).or_default(), lined);
                    (sheets.entry(sheet).or_default(), at)
                }
            };
            match is_error {
                _ if is_shown => flags.shown_by_things.push((at, is_error)),
                true => flags.errors.push(at),
                false => flags.warnings.push(at),
            }
        }
        let fault = |(item, is_error)| Fault { item, is_error };
        Self {
            board: Arc::new(board),
            faults: Arc::new(faults.into_iter().map(fault).collect()),
            sheets: sheets
                .into_iter()
                .map(|(sheet, flags)| (sheet, Arc::new(flags)))
                .collect(),
            sheet_faults: sheet_faults
                .into_iter()
                .map(|(sheet, faults)| (sheet, Arc::new(faults)))
                .collect(),
        }
    }
}

/// The copper and the texts that a finding is about. What is still to route has lines of its own, and areas, whole
/// parts and whole nets are too large to say where something is wrong.
fn to_stripe(finding: &Finding) -> Vec<Item> {
    use drc::Kind::{Length, Skew, Unconnected};
    let is_about_nets = matches!(finding.kind, Kind::Board(Unconnected | Length | Skew));
    if is_about_nets || !matches!(finding.place, Place::Board { .. }) {
        return vec![];
    }
    let items = finding.items.iter().map(|&item| drawn(item));
    items
        .filter(|item| !matches!(item, Item::Zone(_) | Item::PartZone(..) | Item::Footprint(_)))
        .collect()
}

/// What a finding on a sheet is about there.
fn to_line(finding: &Finding, is_error: bool) -> Vec<SheetFault> {
    let Place::Sheet { sheet, at } = finding.place else {
        return vec![];
    };
    let here = finding.symbols.iter().filter(|(on, _)| *on as usize == sheet);
    here.map(|&(_, item)| SheetFault { item, at, is_error }).collect()
}

/// Adds things to those that have a line, each once and as the worst it has.
fn add_faults(all: &mut Vec<SheetFault>, more: Vec<SheetFault>) {
    for fault in more {
        // A wire can be wrong in several places.
        let is_same = |old: &&mut SheetFault| {
            old.item == fault.item && (old.at == fault.at || !matches!(fault.item, Drawn::Wire(_)))
        };
        match all.iter_mut().find(is_same) {
            Some(old) => old.is_error |= fault.is_error,
            None => all.push(fault),
        }
    }
}

impl Workspace {
    /// What has a line under it on this sheet, for as long as its marks show. After an edit the numbers may stand for
    /// other things, so the lines go until the schematic is checked again.
    pub(crate) fn faults_on_sheet(&self) -> Arc<Vec<SheetFault>> {
        let faults = self.checks.marked.sheet_faults.get(&self.sheet);
        let is_shown = self.knows_sheet_faults() && !self.flags_on(DrawingId::Sheet).is_empty();
        faults.filter(|_| is_shown).cloned().unwrap_or_default()
    }

    /// Whether the last findings are about the schematic as it is.
    fn knows_sheet_faults(&self) -> bool {
        let checked = self.checks.schematic.as_ref();
        checked.is_some_and(|checked| Arc::ptr_eq(checked, &self.design.schematic))
    }

    /// The worst that is marked on something on this sheet, and how many more there are.
    pub(crate) fn finding_under(&self, item: Drawn) -> Option<(&Finding, usize)> {
        if self.faults_on_sheet().iter().all(|fault| fault.item != item) {
            return None;
        }
        let here = (self.sheet as u32, item);
        let findings = &self.checks.of(Set::Schematic).findings.as_ref()?.all;
        let is_marked = |finding: &&Finding| {
            let is_open = matches!(finding.severity, Severity::Error | Severity::Warning);
            let is_warning = finding.severity == Severity::Warning;
            is_open && !(is_warning && finding.kind.is_about_library()) && finding.symbols.contains(&here)
        };
        let mut found = findings.iter().filter(is_marked);
        // The worst kinds come first.
        let worst = found.next()?;
        Some((worst, found.count()))
    }

    /// What is striped on the board, for as long as its marks show.
    pub(crate) fn faults(&self) -> Arc<Vec<Fault>> {
        if self.flags_on(DrawingId::Board).is_empty() {
            return Arc::default();
        }
        let all = &self.checks.marked.faults;
        if self.routing.hidden().is_none() {
            return all.clone();
        }
        // Without what is dragged, the rest has other numbers.
        let there = |fault: &Fault| {
            let item = self.unless_dragged(fault.item)?;
            Some(Fault { item, ..*fault })
        };
        Arc::new(all.iter().filter_map(there).collect())
    }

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

    /// The finding that is looked at, unless the drawing has changed since it was found.
    fn finding_in_date(&self) -> Option<(&Chosen, &Finding)> {
        self.chosen_finding()
            .filter(|(chosen, _)| !self.is_out_of_date(chosen.set))
    }

    /// The same, when it is on the board.
    pub(crate) fn finding_on_board(&self) -> Option<(&Chosen, &Finding)> {
        self.finding_in_date()
            .filter(|(_, finding)| matches!(finding.place, Place::Board { .. }))
    }

    /// The mark at the finding that is chosen, or the distance that is wrong. `gap_note` has its words.
    pub(crate) fn chosen_marks(&self, drawing: DrawingId) -> Vec<Mark> {
        let Some((chosen, finding)) = self.finding_in_date() else {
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
        vec![Mark::Gap(gap.from, gap.to, Tone::Error)]
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::Point;

    use ecad_rules::ItemId;

    use super::*;

    fn found(kind: drc::Kind, severity: Severity) -> Finding {
        Finding {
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
        }
    }

    #[test]
    fn warnings_about_libraries_are_not_marked_but_errors_are() {
        let all = [
            found(drc::Kind::LibraryMissing, Severity::Warning),
            found(drc::Kind::SymbolMismatch, Severity::Warning),
            found(drc::Kind::LibraryMismatch, Severity::Error),
        ];
        let marked = Marked::new(all.iter());
        assert_eq!((marked.board.errors.len(), marked.board.warnings.len()), (1, 1));
    }

    #[test]
    fn things_at_fault_are_striped_once_as_the_worst_they_have() {
        let about = |kind, severity, items: Vec<ItemId>| Finding {
            items,
            ..found(kind, severity)
        };
        let (track, via) = (ItemId::Track(1), ItemId::Via(2));
        let all = [
            about(drc::Kind::Clearance, Severity::Warning, vec![track, via]),
            about(drc::Kind::Clearance, Severity::Error, vec![track, ItemId::Zone(0)]),
            about(drc::Kind::Unconnected, Severity::Error, vec![ItemId::Pad(0, 0)]),
            about(drc::Kind::Clearance, Severity::Excluded, vec![ItemId::Track(5)]),
            about(
                drc::Kind::Length,
                Severity::Error,
                vec![ItemId::Track(6), ItemId::Track(7)],
            ),
            about(
                drc::Kind::CourtyardsOverlap,
                Severity::Error,
                vec![ItemId::Footprint(0)],
            ),
        ];
        let marked = Marked::new(all.iter());
        let striped: HashMap<Item, bool> = marked.faults.iter().map(|f| (f.item, f.is_error)).collect();
        assert_eq!(striped, HashMap::from([(Item::Track(1), true), (Item::Via(2), false)]));
        // Those with nothing striped need a mark close up.
        assert_eq!((marked.board.errors.len(), marked.board.shown_by_things.len()), (3, 2));
    }
}
