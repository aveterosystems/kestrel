//! Grouping the parts of a board into the lines of the list. The table on screen and the file both show these.

use std::{cmp::Ordering, collections::HashMap};

use ecad_model::{Board, Footprint, Side};
use ecad_text::Value;
use serde::{Deserialize, Serialize};

use super::{
    column::{Column, NOT_FITTED, filled},
    names::Names,
};
use crate::assembly::{document, natural};

/// What is asked of a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListChoice {
    /// Columns that the design has nothing for are left out.
    pub columns: Vec<Column>,
    /// The list has the parts that are not fitted, on lines of their own.
    pub not_fitted: bool,
    /// The column to sort by, and whether the largest comes first. Otherwise lines go by their first reference.
    pub sort: Option<(Column, bool)>,
}

impl Default for ListChoice {
    fn default() -> Self {
        Self {
            columns: Column::USUAL.to_vec(),
            not_fitted: true,
            sort: None,
        }
    }
}

/// The parts of a board, with one line for each kind of part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartsList {
    pub columns: Vec<ListColumn>,
    pub lines: Vec<PartsLine>,
}

/// A column that the design has something for.
#[derive(Clone, Debug, PartialEq)]
pub struct ListColumn {
    /// The column as it was asked for first.
    pub column: Column,
    /// Other columns asked for that turned out to be the same.
    also: Vec<Column>,
    /// The name that the design uses, which can be another one than was asked for.
    pub title: String,
    /// The names of the property in this design.
    names: Vec<String>,
}

/// Parts that are the same in every column.
#[derive(Clone, Debug, PartialEq)]
pub struct PartsLine {
    /// Where the parts are in the board, in the order of their references.
    pub parts: Vec<u32>,
    pub references: Vec<String>,
    /// What the line says in each column.
    pub texts: Vec<String>,
    pub fitted: bool,
}

impl ListColumn {
    /// Whether this is the column that somebody asks for.
    pub fn is(&self, column: &Column) -> bool {
        let is_name = matches!(column, Column::Property(name) if self.names.contains(name));
        self.column == *column || self.also.contains(column) || is_name
    }
}

impl PartsList {
    /// Parts that are only on the board or marked as not to be bought are left out, and those on the other side when
    /// a side is asked for.
    pub fn new(board: &Board, choice: &ListChoice, side: Option<Side>) -> Self {
        let columns = columns(board, &choice.columns);
        let is_listed = |part: &Footprint| {
            is_bought(part)
                && (choice.not_fitted || !part.flags.do_not_fit)
                && side.is_none_or(|side| part.side == side)
        };
        let all = board.footprints.iter().enumerate();
        let mut parts: Vec<(String, u32, &Footprint)> = all
            .filter(|(_, part)| is_listed(part))
            .map(|(i, part)| (filled(part.reference(), part, board), i as u32, &**part))
            .collect();
        parts.sort_by(|a, b| natural(&a.0, &b.0));
        let mut lines: Vec<PartsLine> = vec![];
        let mut places = HashMap::new();
        for (reference, index, part) in parts {
            let texts: Vec<String> = columns.iter().map(|c| c.column.of(part, &c.names, board)).collect();
            // A part that is not fitted is never counted with those that are, whatever the columns.
            let fitted = !part.flags.do_not_fit;
            let place = *places.entry((texts, fitted)).or_insert_with_key(|(texts, _)| {
                let (parts, references) = (vec![], vec![]);
                let texts = texts.clone();
                lines.push(PartsLine {
                    parts,
                    references,
                    texts,
                    fitted,
                });
                lines.len() - 1
            });
            lines[place].parts.push(index);
            lines[place].references.push(reference);
        }
        for line in &mut lines {
            for (column, text) in columns.iter().zip(&mut line.texts) {
                match column.column {
                    Column::References => *text = line.references.join(", "),
                    Column::Quantity => *text = line.parts.len().to_string(),
                    _ => {}
                }
            }
        }
        let mut list = Self { columns, lines };
        if let Some((column, down)) = &choice.sort {
            list.sort(column, *down);
        }
        list
    }

    /// Lines that are the same in the column stay in the order of their references.
    fn sort(&mut self, column: &Column, down: bool) {
        let Some(at) = self.columns.iter().position(|c| c.is(column)) else {
            return;
        };
        let size = |line: &PartsLine| match column {
            Column::Quantity => Some((0, line.parts.len() as f64)),
            Column::Value => Value::read(&line.texts[at], letters(line.references.first()?)).size(),
            _ => None,
        };
        let lines = std::mem::take(&mut self.lines);
        let mut sized: Vec<_> = lines.into_iter().map(|line| (size(&line), line)).collect();
        sized.sort_by(|(size, line), (other_size, other)| {
            let order = match (size, other_size) {
                (Some(a), Some(b)) => a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => by_name(&line.texts[at], &other.texts[at]),
            };
            if down { order.reverse() } else { order }
        });
        self.lines = sized.into_iter().map(|(_, line)| line).collect();
    }

    /// These lines as a CSV file. Parts that are not fitted are always marked, or somebody would buy them.
    pub fn csv<'a>(&self, lines: impl IntoIterator<Item = &'a PartsLine>) -> String {
        let is_marked = self.columns.iter().any(|c| c.column == Column::DoNotFit);
        let marks = !is_marked && self.lines.iter().any(|line| !line.fitted);
        let extra = |text: &str| marks.then(|| text.to_owned());
        let titles = self.columns.iter().map(|c| c.title.clone());
        let head = titles.chain(extra(Column::DoNotFit.title())).collect();
        let rows = lines.into_iter().map(|line| {
            let mark = extra(if line.fitted { "" } else { NOT_FITTED });
            line.texts.iter().cloned().chain(mark).collect()
        });
        document(std::iter::once(head).chain(rows))
    }
}

/// The columns asked for that the design has something for. Two that turn out to be the same are one.
fn columns(board: &Board, asked: &[Column]) -> Vec<ListColumn> {
    let names = Names::of(board);
    let mut columns: Vec<ListColumn> = vec![];
    for column in asked {
        let (title, names) = match column {
            Column::Property(name) => match names.find(name) {
                Some(own) => (own.title.clone(), own.names.clone()),
                None => continue,
            },
            _ => (column.title().to_owned(), vec![]),
        };
        let is_same = |c: &&mut ListColumn| c.title == title && c.names == names;
        match columns.iter_mut().find(is_same) {
            Some(same) => same.also.push(column.clone()),
            None => {
                let (column, also) = (column.clone(), vec![]);
                columns.push(ListColumn {
                    column,
                    also,
                    title,
                    names,
                });
            }
        }
    }
    columns
}

/// Whether anybody has to buy the part. What has neither a reference nor a value is a drawing.
fn is_bought(part: &Footprint) -> bool {
    let is_drawing = part.reference().is_empty() && part.value().is_empty();
    !part.flags.not_in_bom && !part.flags.board_only && !is_drawing
}

/// The letters a reference starts with, which tell the kind of part.
pub(super) fn letters(reference: &str) -> &str {
    let end = reference.find(|c: char| !c.is_alphabetic()).unwrap_or(reference.len());
    &reference[..end]
}

fn by_name(a: &str, b: &str) -> Ordering {
    natural(&a.to_lowercase(), &b.to_lowercase())
}
