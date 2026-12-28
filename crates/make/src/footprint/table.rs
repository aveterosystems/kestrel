//! The pads of a land pattern from a table: number, x, y, width and height, and after those the shape and the hole.

use super::{DrawnPad, DrawnShape};
use crate::cells::rows;

/// What the columns hold when no line of titles says so.
const COLUMNS: [Column; 7] = [
    Column::Number,
    Column::X,
    Column::Y,
    Column::Width,
    Column::Height,
    Column::Shape,
    Column::Hole,
];

/// What stands between the width and the height of a slot.
const ACROSS: [char; 3] = ['x', 'X', '×'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Number,
    X,
    Y,
    Width,
    Height,
    Shape,
    Hole,
    Other,
}

/// The pads of a table, one for each line, with x to the right, y down and lengths in millimetres. An error says which
/// line can't be read.
pub fn pads_from_table(text: &str) -> Result<Vec<DrawnPad>, String> {
    let mut rows = rows(text);
    let titles = rows.first().and_then(|row| titles(row));
    if titles.is_some() {
        rows.remove(0);
    }
    let columns = titles.unwrap_or(COLUMNS.to_vec());
    if rows.is_empty() {
        return Err("The table is empty. Paste one pad on each line: number, x, y, width, height.".into());
    }
    rows.iter().map(|row| pad(row, &columns)).collect()
}

fn pad(row: &[String], columns: &[Column]) -> Result<DrawnPad, String> {
    let of = |column: Column| {
        let at = columns.iter().position(|other| *other == column);
        at.and_then(|at| row.get(at)).map_or("", |text| text.trim())
    };
    let number = of(Column::Number);
    if row.len() > columns.len() {
        return Err(format!(
            "The line of pad {number} has more than {} figures. A slot is one of them, such as 0.6x1.7.",
            columns.len()
        ));
    }
    let length = |column: Column, name: &str| {
        figure(of(column))
            .ok_or_else(|| format!("Pad {number} has no {name}. Each line needs number, x, y, width and height."))
    };
    Ok(DrawnPad {
        number: number.to_owned(),
        at: [length(Column::X, "x")?, length(Column::Y, "y")?],
        size: [length(Column::Width, "width")?, length(Column::Height, "height")?],
        shape: match &*of(Column::Shape).to_lowercase() {
            "" | "rounded" | "roundrect" => DrawnShape::Rounded,
            "square" | "rect" | "rectangle" => DrawnShape::Square,
            "round" | "circle" | "oval" => DrawnShape::Round,
            other => {
                return Err(format!(
                    "Pad {number} has the shape “{other}”. Write rounded, square or round."
                ));
            }
        },
        hole: match of(Column::Hole) {
            "" | "-" => [0.; 2],
            slot if slot.contains(ACROSS) => {
                let sides: Vec<f64> = slot
                    .split(ACROSS)
                    .map(figure)
                    .collect::<Option<_>>()
                    .unwrap_or_default();
                let sides = sides.try_into();
                sides.map_err(|_| format!("Couldn't read the slot “{slot}” of pad {number}. Write 0.6x1.7."))?
            }
            _ => [length(Column::Hole, "hole")?; 2],
        },
    })
}

/// A length in millimetres.
fn figure(text: &str) -> Option<f64> {
    let text = text.to_lowercase().replace("mm", "").replace(['−', '–'], "-");
    text.trim().parse::<f64>().ok().filter(|length| length.is_finite())
}

/// What the columns hold, if this is a line of titles.
fn titles(row: &[String]) -> Option<Vec<Column>> {
    let column = |cell: &String| match cell.to_lowercase().trim_end_matches("(mm)").trim() {
        "pad" | "pin" | "number" | "no" | "no." | "#" => Column::Number,
        "x" => Column::X,
        "y" => Column::Y,
        "width" | "w" | "size x" => Column::Width,
        "height" | "length" | "h" | "l" | "size y" => Column::Height,
        "shape" => Column::Shape,
        "hole" | "drill" => Column::Hole,
        _ => Column::Other,
    };
    let columns: Vec<Column> = row.iter().map(column).collect();
    (columns.contains(&Column::X) && columns.contains(&Column::Y)).then_some(columns)
}
