//! Which columns each table has.

use std::borrow::Cow;

use ecad_check::finish::Unfinished;
use ecad_fab::Column as BomColumn;
use ecad_model::{NetId, Point};

use crate::{
    bom::BomRows,
    design::{Design, connections::Connections},
    layout::TableTab,
    layout_needs::Listed,
    panels::tables::{
        areas::OF_AREAS,
        changes::OF_CHANGES,
        finish::OF_FINISH,
        found::{Found, OF_BOARD, OF_SCHEMATIC},
        holes::OF_HOLES,
        needs::OF_NEEDS,
    },
    settings::Unit,
};

/// The heading of a column, and how it is laid out.
#[derive(Clone)]
pub(crate) struct Column {
    pub title: Cow<'static, str>,
    pub width: Width,
    pub right: bool,
}

/// How much room a column has.
#[derive(Clone, Copy)]
pub(crate) enum Width {
    /// Per cent of the table.
    Share(f32),
    /// What the others leave, shared with others like it.
    Rest,
    Pixels(f32),
    /// What the others leave, and never less than these pixels.
    RestFrom(f32),
}

/// One table over one design.
#[derive(Clone, Copy)]
pub(crate) struct Table<'a> {
    pub design: &'a Design,
    /// `None` until it is worked out.
    pub connections: Option<&'a Connections>,
    pub tab: TableTab,
    /// The bill of materials and its columns, when the parts are listed by kind.
    pub bom: Option<BomRows<'a>>,
    /// Only these nets, in the order of their numbers.
    pub only: Option<&'a [NetId]>,
    /// What the checks found: those of the schematic for its own table, and those of the board for all others.
    /// `None` until they have run.
    pub found: Option<Found<'a>>,
    pub unit: Unit,
    /// Where places are measured from.
    pub from: Point,
    /// What differs from an earlier version, when the design is compared with one.
    pub changes: Option<&'a [ecad_compare::Difference]>,
    /// What the circuit needs of its layout, once that is worked out.
    pub needs: Option<&'a [Listed]>,
    /// What looks unfinished on the board, once that is worked out.
    pub unfinished: Option<&'a [Unfinished]>,
}

/// The tabs, each under the first of its tables. That of the checks holds those of the board, of the
/// schematic, of what the layout needs and of what looks unfinished, and the list holds one for each kind of thing listed, as Altium's PCB List does.
pub(crate) const TABS: [(TableTab, &str); 3] = [
    (TableTab::Drc, "Checks"),
    (TableTab::Nets, "List"),
    (TableTab::Parts, "Bill of materials"),
];

/// The kinds of thing the list can hold.
pub(crate) const LISTED: [(TableTab, &str); 7] = [
    (TableTab::Nets, "Nets"),
    (TableTab::Tracks, "Tracks"),
    (TableTab::Vias, "Vias"),
    (TableTab::Areas, "Copper areas"),
    (TableTab::Holes, "Holes"),
    (TableTab::TestPoints, "Test points"),
    (TableTab::Changes, "Changes"),
];

/// The tab a table is under.
pub(crate) fn tab_of(table: TableTab) -> TableTab {
    match table {
        TableTab::Drc | TableTab::Erc | TableTab::Needs | TableTab::Finish => TableTab::Drc,
        TableTab::Nets
        | TableTab::Tracks
        | TableTab::Vias
        | TableTab::Areas
        | TableTab::Holes
        | TableTab::TestPoints
        | TableTab::Changes => TableTab::Nets,
        TableTab::Parts => TableTab::Parts,
    }
}

const OF_NETS: &[Column] = &[
    col("Net", 0.),
    col("Class", 10.),
    num("Pins", 7.),
    num("Vias", 7.),
    col("Layers", 10.),
    num("Length", 9.),
    num("Width", 12.),
    num("Carries", 9.),
    num("To route", 9.),
    num("Checks", 9.),
];

const OF_PARTS: &[Column] = &[
    col("Part", 10.),
    col("Value", 22.),
    col("Footprint", 0.),
    col("Sheet", 14.),
    num("Pads", 9.),
];

const OF_TRACKS: &[Column] = &[
    col("Net", 0.),
    col("Layer", 14.),
    num("Width", 13.),
    num("Length", 13.),
    num("Resistance", 16.),
    num("Max current", 16.),
];

const OF_VIAS: &[Column] = &[
    col("Net", 0.),
    num("Diameter", 20.),
    num("Hole", 14.),
    num("Position", 34.),
];

const OF_TEST_POINTS: &[Column] = &[col("Net", 0.), col("Pad", 16.), col("Side", 14.), num("Position", 34.)];

impl Table<'_> {
    pub(crate) fn columns(&self) -> Cow<'static, [Column]> {
        if let (TableTab::Parts, Some(bom)) = (self.tab, self.bom) {
            return Cow::Owned(bom_columns(bom));
        }
        Cow::Borrowed(match self.tab {
            TableTab::Nets => OF_NETS,
            TableTab::Parts => OF_PARTS,
            TableTab::Tracks => OF_TRACKS,
            TableTab::Vias => OF_VIAS,
            TableTab::Areas => OF_AREAS,
            TableTab::Holes => OF_HOLES,
            TableTab::TestPoints => OF_TEST_POINTS,
            TableTab::Changes => OF_CHANGES,
            TableTab::Needs => OF_NEEDS,
            TableTab::Finish => OF_FINISH,
            TableTab::Drc => OF_BOARD,
            TableTab::Erc => OF_SCHEMATIC,
        })
    }

    /// The room at the left for boxes to tick or for marks of lines in doubt, in pixels.
    pub(crate) fn gutter(&self) -> f32 {
        let has_marks = |bom: BomRows| !bom.only_doubts && !bom.review.doubts.is_empty();
        match self.bom {
            Some(bom) if bom.has_boxes => 28.,
            Some(bom) if has_marks(bom) => 14.,
            _ => 0.,
        }
    }

    pub(crate) fn len(&self) -> usize {
        let design = self.design;
        match self.tab {
            TableTab::Nets => design.facts.net_list.len(),
            TableTab::Parts => self
                .bom
                .map_or(design.facts.part_list.len(), |bom| bom.list.lines.len()),
            TableTab::Tracks => design.board.tracks.len(),
            TableTab::Vias => design.board.vias.len(),
            TableTab::Areas => design.board.zones.len(),
            TableTab::Holes => design.facts.holes.len(),
            TableTab::TestPoints => design.facts.test_points.len(),
            TableTab::Changes => self.changes.map_or(0, <[_]>::len),
            TableTab::Needs => self.needs.map_or(0, <[_]>::len),
            TableTab::Finish => self.unfinished.map_or(0, <[_]>::len),
            TableTab::Drc | TableTab::Erc => self.found.map_or(0, |found| found.findings.all.len()),
        }
    }
}

/// How wide the sentences about lines in doubt are, in pixels.
const DOUBTS: f32 = 440.;

/// The columns that the user chose, as wide as they made them. The last one takes the room that is left. What is in
/// doubt goes in front of them when it is asked for.
fn bom_columns(bom: BomRows) -> Vec<Column> {
    let BomRows { list, set, .. } = bom;
    let last = list.columns.len().saturating_sub(1);
    let one = |(i, shown): (usize, &ecad_fab::ListColumn)| {
        let width = set.width(&shown.column);
        Column {
            title: match shown.column {
                BomColumn::Quantity => "Qty".into(),
                BomColumn::References => "Parts".into(),
                _ => shown.title.clone().into(),
            },
            width: if i == last {
                Width::RestFrom(width)
            } else {
                Width::Pixels(width)
            },
            right: shown.column == BomColumn::Quantity,
        }
    };
    let doubt = bom.only_doubts.then(|| Column {
        title: "To check".into(),
        width: Width::Pixels(DOUBTS),
        right: false,
    });
    doubt
        .into_iter()
        .chain(list.columns.iter().enumerate().map(one))
        .collect()
}

pub(super) const fn col(title: &'static str, width: f32) -> Column {
    column(title, width, false)
}

pub(super) const fn num(title: &'static str, width: f32) -> Column {
    column(title, width, true)
}

/// A column with its share of the width in per cent, or with what is left when that is 0.
const fn column(title: &'static str, width: f32, right: bool) -> Column {
    Column {
        title: Cow::Borrowed(title),
        width: if width > 0. { Width::Share(width) } else { Width::Rest },
        right,
    }
}
