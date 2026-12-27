//! Pins from a table that was copied out of a datasheet or a spreadsheet.
//!
//! Columns are set apart by tabs, `|`, `;`, two spaces or more, commas or single spaces: the first of these that every
//! line has. A line of titles says what is in each. Without one, the column whose texts are all pin numbers holds
//! those, the one whose texts are all kinds of pins says that, and the first of the others is the name.

use std::collections::HashSet;

use super::{
    kind::by_words,
    pin::{Pin, Side, numbers},
};

/// What a column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Number,
    Name,
    Kind,
    Group,
    Unit,
    Side,
    Other,
}

const TITLES: [(Column, &[&str]); 6] = [
    (
        Column::Number,
        &[
            "pin",
            "number",
            "no",
            "no.",
            "pin no.",
            "pin no",
            "pin number",
            "pin #",
            "#",
            "pad",
            "ball",
            "num",
        ],
    ),
    (
        Column::Name,
        &["name", "pin name", "symbol", "signal", "signal name", "mnemonic"],
    ),
    (
        Column::Kind,
        &[
            "type",
            "kind",
            "i/o",
            "i/o type",
            "pin type",
            "electrical type",
            "direction",
        ],
    ),
    (Column::Group, &["group", "function group", "interface", "bank", "port"]),
    (Column::Unit, &["unit", "part", "gate"]),
    (Column::Side, &["side"]),
];

/// The pins of a table, one for each line that has a number. An error says which line can't be read.
pub fn from_table(text: &str) -> Result<Vec<Pin>, String> {
    let mut rows = rows(text);
    if rows.is_empty() {
        return Err("The table is empty. Paste one pin on each line, with its number and name.".into());
    }
    let columns = match titles(&rows[0]) {
        Some(columns) => {
            rows.remove(0);
            columns
        }
        None => guessed(&rows)?,
    };
    let mut pins = vec![];
    for row in &rows {
        let of = |column: Column| {
            let at = columns.iter().position(|other| *other == column);
            at.and_then(|at| row.get(at)).map_or("", |text| text.trim())
        };
        if of(Column::Number).is_empty() {
            // A second line of a description, or a title between two parts of the table.
            continue;
        }
        numbers(of(Column::Number))?;
        pins.push(Pin {
            number: of(Column::Number).to_owned(),
            name: of(Column::Name).to_owned(),
            kind: by_words(of(Column::Kind)),
            group: of(Column::Group).to_owned(),
            unit: of(Column::Unit).to_owned(),
            side: side(of(Column::Side)),
        });
    }
    match pins.is_empty() {
        true => Err("The table has no pins. Paste one on each line, with its number and name.".into()),
        false => Ok(pins),
    }
}

/// The table as cells, by the first separator that every line has.
fn rows(text: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
        .collect();
    // Lines under the title of a table in Markdown.
    let rule = |line: &&str| !line.trim().chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '+'));
    let lines: Vec<&str> = lines.into_iter().filter(rule).collect();
    let all_have = |separator: &str| {
        // Tabs at the start stand for empty cells, spaces for nothing.
        let cells = |line: &&str| {
            if separator == "\t" {
                line.contains(separator)
            } else {
                line.trim().contains(separator)
            }
        };
        lines.iter().all(cells)
    };
    let separator = ["\t", "|", ";", "  ", ","]
        .into_iter()
        .find(|separator| all_have(separator));
    let cells = |line: &&str| -> Vec<String> {
        let line = match separator {
            Some("|") => line.trim().trim_matches('|'),
            // An empty first cell keeps its place.
            Some("\t") => line,
            _ => line.trim(),
        };
        let own = |cell: &str| cell.trim().trim_matches('"').trim().to_owned();
        match separator {
            Some("  ") => line
                .split("  ")
                .filter(|cell| !cell.trim().is_empty())
                .map(own)
                .collect(),
            Some(separator) => line.split(separator).map(own).collect(),
            None => line.split_whitespace().map(own).collect(),
        }
    };
    lines.iter().map(cells).collect()
}

/// What the columns hold, if this is a line of titles.
fn titles(row: &[String]) -> Option<Vec<Column>> {
    let columns: Vec<Column> = row
        .iter()
        .map(|cell| {
            let cell = cell.to_lowercase();
            let known = TITLES.iter().find(|(_, words)| words.contains(&&*cell));
            known.map_or(Column::Other, |(column, _)| *column)
        })
        .collect();
    let has = |column| columns.contains(&column);
    (has(Column::Number) && columns.len() > 1).then(|| match has(Column::Name) {
        true => columns.clone(),
        // `Pin` can be the title of the names, but then there is one for the numbers as well.
        false => named(columns.clone()),
    })
}

/// With the first column that isn't known as the names.
fn named(mut columns: Vec<Column>) -> Vec<Column> {
    if let Some(name) = columns.iter_mut().find(|column| **column == Column::Other) {
        *name = Column::Name;
    }
    columns
}

/// What the columns hold by what is in them.
fn guessed(rows: &[Vec<String>]) -> Result<Vec<Column>, String> {
    let count = rows.iter().map(Vec::len).max().unwrap_or(0);
    let column = |n: usize| {
        rows.iter()
            .filter_map(move |row| row.get(n))
            .filter(|cell| !cell.is_empty())
    };
    let mut columns = vec![Column::Other; count];
    let is_numbers = |n: &usize| {
        let mut seen = HashSet::new();
        column(*n).count() * 2 > rows.len() && column(*n).all(|cell| looks_like_number(cell) && seen.insert(cell))
    };
    let number = (0..count).find(is_numbers);
    let number = number.ok_or("No column has a number for every pin. Add a line of titles: Number, Name, Type.")?;
    columns[number] = Column::Number;
    let is_kinds =
        |n: &usize| *n != number && column(*n).count() > 0 && column(*n).all(|cell| by_words(cell).is_some());
    // Names such as IN and OUT are words for kinds too, so the names come first and need another column.
    let name = (0..count)
        .find(|n| *n != number && !is_kinds(n))
        .or((0..count).find(|n| *n != number));
    if let Some(name) = name {
        columns[name] = Column::Name;
    }
    if let Some(kinds) = (0..count).find(|n| Some(*n) != name && is_kinds(n)) {
        columns[kinds] = Column::Kind;
    }
    Ok(columns)
}

/// `3`, `B2`, `3, 8` or `4-7`: up to two letters and then digits.
fn looks_like_number(cell: &str) -> bool {
    let one = |text: &str| {
        let digits = text.trim_start_matches(|c: char| c.is_ascii_uppercase());
        text.len() - digits.len() <= 2 && !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit())
    };
    let mut parts = cell
        .split([',', '-', '–', ' '])
        .filter(|part| !part.is_empty())
        .peekable();
    parts.peek().is_some() && parts.all(one)
}

fn side(text: &str) -> Option<Side> {
    Some(match &*text.to_lowercase() {
        "left" => Side::Left,
        "right" => Side::Right,
        "top" => Side::Top,
        "bottom" => Side::Bottom,
        _ => return None,
    })
}
