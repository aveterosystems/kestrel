//! The cover of a project: a sheet of its own as page 1, with the title, what the board does, its key figures and a list
//! of the sheets. The title, the revision and the date are those of its title block, so they never differ from it.

use std::sync::Arc;

use ecad_edit::schematic::{Command, New, NewSheet, SheetItem, SheetSource, merged, new_sheet_file, new_table};
use ecad_edit::{PageSetting, TitleLine};
use ecad_model::*;
use ecad_nets::{Item, Paper};

use super::{COVER, boxes, drawing, kinds};
use crate::Error;
use crate::symbols::{extent, letters};
use crate::writing::Written;

/// What the cover says beside the title block and the list of sheets.
#[derive(Clone, Debug, Default)]
pub struct Cover {
    /// What the board is and does, in a few sentences.
    pub about: Arc<str>,
    /// Such as "Supply" and "USB-C, 5 V, 3 A".
    pub figures: Vec<(Arc<str>, Arc<str>)>,
}

/// The first cell of each of its tables, by which they are found again.
const CONTENTS: &str = "Page";
const FIGURES: &str = "Key figures";

/// The left edge of everything, and the widest a line may be on A4.
const LEFT: Nm = 25 * MM;
const WIDE: Nm = 247 * MM;
const TITLE_AT: Nm = 42 * MM;
const ABOUT_AT: Nm = 57 * MM;
/// The highest that the tables stand, and how far below a long text about the board.
const TABLES_AT: Nm = 78 * MM;
const BELOW_ABOUT: Nm = 8 * MM;
/// What stays free below the list of sheets, and below the key figures, which stand over the title block.
const FOOT: Nm = 14 * MM;
const TITLE_BLOCK: Nm = 48 * MM;
/// The columns of the list of sheets, and where the key figures begin at its right.
const PAGE: Nm = 14 * MM;
const NAME: Nm = 42 * MM;
const HOLDS: Nm = 84 * MM;
const FIGURES_AT: Nm = 177 * MM;
const LABEL: Nm = 35 * MM;
const VALUE: Nm = 60 * MM;
const LETTERS: Nm = 18 * MM / 10;
/// Behind the heads of the tables.
const HEAD: u32 = 0xe2e7ee;
/// The room round the text of a cell.
const INSET: Nm = 15 * MM / 10;

/// Adds the sheet of the cover, if there is none.
pub(super) fn add(written: &mut Written) -> Result<(), Error> {
    if place(&written.schematic).is_some() {
        return Ok(());
    }
    let source = SheetSource::New(new_sheet_file(&written.schematic, COVER, |_| false));
    let size = drawing::cover_size();
    written.run(Command::AddSheet(Box::new(NewSheet {
        on: written.schematic.instances[0].sheet as u32,
        at: Point::new(254 * MM / 10, 254 * MM / 10),
        size,
        name: COVER.into(),
        source,
    })))
}

/// The use of the sheet that is the cover.
fn place(schematic: &Schematic) -> Option<usize> {
    let mut uses = schematic.instances.iter();
    uses.position(|one| one.parent == Some(0) && *one.name == *COVER)
}

/// Fills in the cover, if there is one, after everything else is in its place. Without `cover` only its list of sheets
/// is brought up to date.
pub(super) fn fill(written: &mut Written, cover: Option<&Cover>) -> Result<(), Error> {
    let Some(instance) = place(&written.schematic) else {
        return Ok(());
    };
    number_pages(written, instance)?;
    let sheet = written.schematic.instances[instance].sheet as u32;
    let here = written.schematic.sheets[sheet as usize].clone();
    clear(written, sheet, cover.is_some())?;
    let is_first = |table: &&Table, says: &str| table.cells.first().is_some_and(|cell| *cell.text == *says);
    let old = here.tables.iter().find(|table| is_first(table, CONTENTS));
    let words = cover.map(|cover| words(cover, &here.title)).unwrap_or_default();
    let down = match (cover, old) {
        (None, Some(old)) => old.at.y,
        _ => below(&words),
    };
    let contents = contents(&written.schematic, instance, down);
    let has_figures = cover.filter(|cover| !cover.figures.is_empty());
    let figures = has_figures.map(|cover| figures(cover, down));
    let stays = here
        .tables
        .iter()
        .find(|table| cover.is_none() && is_first(table, FIGURES));
    let paper = paper(&here.title.paper, &contents, figures.as_ref().or(stays));
    if *paper != *here.title.paper {
        written.run(Command::Page {
            sheets: vec![sheet],
            to: PageSetting::Paper(Paper::read(paper)),
        })?;
    }
    let mut new: Vec<New> = words.into_iter().map(New::Text).collect();
    new.extend([Some(contents), figures].into_iter().flatten().map(New::Table));
    written.run(Command::Add { sheet, new })
}

/// Where the tables begin: below the last text.
fn below(words: &[SchText]) -> Nm {
    let ends = words
        .iter()
        .map(|text| extent(&text.text, text.at, 0.0, &text.style).max.y);
    ends.max().map_or(TABLES_AT, |end| (end + BELOW_ABOUT).max(TABLES_AT))
}

/// The paper that the cover has, or the next larger one that its tables have room on.
fn paper<'a>(own: &'a str, contents: &Table, figures: Option<&Table>) -> &'a str {
    let end = |table: &Table| table.at.y + table.rows.iter().sum::<Nm>();
    let needed = (end(contents) + FOOT).max(figures.map_or(0, |table| end(table) + TITLE_BLOCK));
    let has_room = |paper: &&str| ecad_nets::paper(paper).1 >= needed;
    let all = [own, "A4", "A3", "A2", "A1", "A0"];
    all.into_iter().find(has_room).unwrap_or("A0")
}

/// Makes the cover page 1 and the block diagram page 2, with the others after them in their order.
fn number_pages(written: &mut Written, cover: usize) -> Result<(), Error> {
    let others = (1..written.schematic.instances.len()).filter(|&one| one != cover);
    let order: Vec<usize> = [cover, 0].into_iter().chain(others).collect();
    for (n, instance) in order.into_iter().enumerate() {
        let page: Arc<str> = (n + 1).to_string().into();
        if written.schematic.instances[instance].page != page {
            written.run(Command::SetPage { instance, page })?;
        }
    }
    Ok(())
}

/// Takes away the list of sheets, and with `all` every other text and the key figures too. Pictures, such as a logo,
/// and drawings stay.
fn clear(written: &mut Written, sheet: u32, all: bool) -> Result<(), Error> {
    let here = &written.schematic.sheets[sheet as usize];
    let is_ours = |table: &Table| {
        let first = table.cells.first().map(|cell| &*cell.text);
        first == Some(CONTENTS) || all && first == Some(FIGURES)
    };
    let tables = here.tables.iter().enumerate().filter(|(_, table)| is_ours(table));
    let tables = tables.map(|(n, _)| Item::Table(n as u32));
    let texts = (0..here.texts.len() as u32).filter(|_| all).map(Item::Text);
    let items: Vec<SheetItem> = tables.chain(texts).map(|item| SheetItem { sheet, item }).collect();
    if items.is_empty() {
        return Ok(());
    }
    written.run(Command::Delete { items })
}

/// Sets lines of the title blocks of the cover and of the block diagram. The other sheets get them too, where they say
/// nothing yet or what the block diagram said before.
pub(super) fn set_title(written: &mut Written, lines: &[(TitleLine, Arc<str>)]) -> Result<(), Error> {
    let ours = [Some(0), place(&written.schematic)].map(|one| Some(written.schematic.instances[one?].sheet));
    for (line, text) in lines {
        let all = written.schematic.sheets.iter().enumerate();
        let was = line.of(&written.schematic.sheets[written.schematic.instances[0].sheet].title);
        let follows = |n: usize, sheet: &Sheet| {
            let says = line.of(&sheet.title);
            ours.contains(&Some(n)) || says.is_empty() || says == was
        };
        let sheets = all.filter(|(n, sheet)| follows(*n, sheet)).map(|(n, _)| n as u32);
        written.run(Command::Page {
            sheets: sheets.collect(),
            to: PageSetting::Line(*line, text.clone()),
        })?;
    }
    Ok(())
}

/// The title, the line below it and what the board does.
fn words(cover: &Cover, title: &Title) -> Vec<SchText> {
    let mut words = Vec::new();
    if !title.title.is_empty() {
        let mut look = letters(8 * MM, HAlign::Left, VAlign::Bottom);
        look.bold = true;
        let room = extent(&title.title, Point::ZERO, 0.0, &look);
        // A long title gets smaller letters.
        let size = (look.size.1 * WIDE / (room.max.x - room.min.x).max(WIDE)).max(3 * MM);
        look.size = (size, size);
        let mut title = text("${TITLE}".to_owned(), TITLE_AT, look);
        // Bold letters begin this far right of their place.
        title.at.x -= size * 15 / 100;
        words.push(title);
    }
    let lines = [
        (&title.revision, "Revision ${REVISION}"),
        (&title.date, "${ISSUE_DATE}"),
        (&title.company, "${COMPANY}"),
    ];
    let lines = lines
        .into_iter()
        .filter(|(says, _)| !says.is_empty())
        .map(|(_, line)| line);
    let line = lines.collect::<Vec<_>>().join("    ");
    if !line.is_empty() {
        words.push(text(
            line,
            TITLE_AT + 8 * MM,
            letters(25 * MM / 10, HAlign::Left, VAlign::Bottom),
        ));
    }
    if !cover.about.trim().is_empty() {
        let look = letters(2 * MM, HAlign::Left, VAlign::Top);
        let about = ecad_text::wrap(cover.about.trim(), &look, WIDE * 3 / 4);
        words.push(text(about, ABOUT_AT, look));
    }
    words
}

fn text(says: String, down: Nm, style: TextStyle) -> SchText {
    SchText {
        text: says.into(),
        at: Point::new(LEFT, down),
        angle: 0.0,
        style,
        visible: true,
        boxed: None,
        src: None,
    }
}

/// The list of all sheets but the cover, by their pages.
fn contents(schematic: &Schematic, cover: usize, down: Nm) -> Table {
    let mut rows = vec![[CONTENTS.to_owned(), "Sheet".to_owned(), "What it holds".to_owned()]];
    let mut sheets: Vec<(u32, usize)> = schematic
        .instances
        .iter()
        .enumerate()
        .filter(|(n, _)| *n != cover)
        .map(|(n, one)| (one.page.parse().unwrap_or(u32::MAX), n))
        .collect();
    sheets.sort_unstable();
    for &(_, n) in &sheets {
        let one = &schematic.instances[n];
        let (name, holds) = match n {
            0 => (drawing::HEADING.to_owned(), "How the sheets are joined".to_owned()),
            _ => (one.name.to_string(), boxes::said_of_sheet(schematic, n)),
        };
        rows.push([one.page.to_string(), name, holds]);
    }
    let mut table = table(&rows, [PAGE, NAME, HOLDS], Point::new(LEFT, down));
    for (row, (_, n)) in sheets.into_iter().enumerate() {
        // The colour of its box on the diagram finds a sheet again here.
        if let Some(colour) = boxes::colour_of_sheet(schematic, n) {
            table.cells[(row + 1) * 3 + 1].fill = SchFill::Colour(colour);
        }
    }
    table
}

fn figures(cover: &Cover, down: Nm) -> Table {
    let head = [FIGURES.to_owned(), String::new()];
    let rows = cover
        .figures
        .iter()
        .map(|(label, value)| [label.to_string(), value.to_string()]);
    let rows: Vec<[String; 2]> = [head].into_iter().chain(rows).collect();
    let table = table(&rows, [LABEL, VALUE], Point::new(FIGURES_AT, down));
    // The heading stands over both columns.
    merged(&table, &[0, 1])
}

/// A table with a bold first row, each row as high as its longest text needs.
fn table<const N: usize>(rows: &[[String; N]], columns: [Nm; N], at: Point) -> Table {
    let look = letters(LETTERS, HAlign::Left, VAlign::Middle);
    let mut table = new_table(rows.len(), N, (columns[0], LETTERS), look.clone());
    (table.at, table.columns) = (at, columns.to_vec());
    for (n, row) in rows.iter().enumerate() {
        let mut most = 1;
        for (k, says) in row.iter().enumerate() {
            let cell = &mut table.cells[n * N + k];
            let broken = ecad_text::wrap(says, &look, columns[k] - 2 * INSET);
            most = most.max(broken.lines().count());
            cell.text = says.as_str().into();
            cell.style.bold = n == 0;
            if n == 0 {
                cell.fill = SchFill::Colour(kinds::opaque(HEAD));
            }
        }
        table.rows[n] = most as Nm * LETTERS * 8 / 5 + 2 * INSET;
    }
    table
}
