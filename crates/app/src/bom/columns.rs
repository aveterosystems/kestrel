//! A set of columns for the bill of materials, and changing it.

use ecad_fab::{Column, ListChoice, ListColumn};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::{take, take_list};

/// How narrow and how wide a column can be made, in pixels.
const NARROWEST: f32 = 44.;
const WIDEST: f32 = 900.;

/// Which columns there are and in what order, how wide they are, and how the lines are sorted.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct ColumnSet {
    columns: Vec<ShownColumn>,
    /// Parts that are not fitted are listed as well.
    pub not_fitted: bool,
    /// The column to sort by, and whether the largest comes first.
    pub sort: Option<(Column, bool)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct ShownColumn {
    column: Column,
    /// In pixels, once the user has changed it.
    #[serde(default)]
    width: Option<f32>,
}

impl ColumnSet {
    pub(crate) fn new(columns: impl IntoIterator<Item = Column>, not_fitted: bool) -> Self {
        let columns = columns.into_iter().map(|column| ShownColumn { column, width: None });
        Self {
            columns: columns.collect(),
            not_fitted,
            sort: None,
        }
    }

    /// What can be read of a saved set. `None` when no column is left of it.
    pub(super) fn read(value: &Value) -> Option<Self> {
        let mut read = vec![];
        take_list(value.get("columns")?, &mut read);
        let mut set = Self::new([], true);
        for ShownColumn { column, width } in read {
            if !set.has(&column) {
                let width = width.filter(|width| width.is_finite());
                let width = width.map(|width| width.clamp(NARROWEST, WIDEST));
                set.columns.push(ShownColumn { column, width });
            }
        }
        take(value, "not_fitted", &mut set.not_fitted);
        take(value, "sort", &mut set.sort);
        (!set.columns.is_empty()).then_some(set)
    }

    /// What this asks of the list.
    pub(crate) fn choice(&self) -> ListChoice {
        ListChoice {
            columns: self.columns.iter().map(|c| c.column.clone()).collect(),
            not_fitted: self.not_fitted,
            sort: self.sort.clone(),
        }
    }

    /// Whether the list is the same but for how it is sorted and how wide its columns are.
    pub(super) fn lists_like(&self, other: &Self) -> bool {
        let columns = |set: &Self| set.choice().columns;
        columns(self) == columns(other) && self.not_fitted == other.not_fitted
    }

    fn has(&self, column: &Column) -> bool {
        self.columns.iter().any(|c| c.column == *column)
    }

    pub(super) fn show(&mut self, column: Column) {
        if !self.has(&column) {
            self.columns.push(ShownColumn { column, width: None });
        }
    }

    /// Takes out a column of the list, with others that show the same in this design.
    pub(super) fn hide(&mut self, shown: &ListColumn) {
        self.columns.retain(|c| !shown.is(&c.column));
        if self.sort.as_ref().is_some_and(|(column, _)| shown.is(column)) {
            self.sort = None;
        }
    }

    /// Puts a column in front of another, or at the end.
    pub(super) fn move_before(&mut self, column: &Column, next: Option<&Column>) {
        if next == Some(column) {
            return;
        }
        let Some(from) = self.columns.iter().position(|c| c.column == *column) else {
            return;
        };
        let moved = self.columns.remove(from);
        let to = next.and_then(|next| self.columns.iter().position(|c| c.column == *next));
        self.columns.insert(to.unwrap_or(self.columns.len()), moved);
    }

    pub(crate) fn width(&self, column: &Column) -> f32 {
        let own = self.columns.iter().find(|c| c.column == *column);
        own.and_then(|c| c.width).unwrap_or(match column {
            Column::Quantity => 64.,
            Column::References => 210.,
            Column::Value => 150.,
            Column::Footprint => 190.,
            Column::Description => 260.,
            Column::DoNotFit => 90.,
            Column::Property(_) => 160.,
        })
    }

    /// Makes a column as wide as this, or as wide as it was at first.
    pub(super) fn resize(&mut self, column: &Column, width: Option<f32>) {
        if let Some(c) = self.columns.iter_mut().find(|c| c.column == *column) {
            c.width = width.map(|width| width.clamp(NARROWEST, WIDEST));
        }
    }

    /// Sorts by a column, the other way round when it is sorted by it already.
    pub(super) fn sort_by(&mut self, column: &Column) {
        let down = self.sort.as_ref().is_some_and(|(by, down)| by == column && !down);
        self.sort = Some((column.clone(), down));
    }
}
