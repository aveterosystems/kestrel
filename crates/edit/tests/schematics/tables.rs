//! Tables on a sheet: their rows, columns and merged cells, and how they come back from a file.

use std::collections::BTreeSet;

use ecad_edit::outline::Grip;
use ecad_edit::schematic::*;
use ecad_kicad::load_schematic;
use ecad_model::*;
use ecad_nets::Item;

use super::common::Folder;
use super::saved::{listed, saved};
use super::small::{STEP, Small, at, on, style};

const TABLE: Item = Item::Table(0);
const EMPTY: &str = "(kicad_sch (version 20260306) (generator \"eeschema\") (uuid \
                     \"11111111-1111-1111-1111-111111111111\") (paper \"A4\") (lib_symbols) (sheet_instances (path \"/\" \
                     (page \"1\"))))";

/// Three rows of three cells, ten steps wide and two high, that say `a1` to `c3`.
fn table() -> Table {
    let mut table = new_table(3, 3, (10 * STEP, 2 * STEP), style());
    for (n, cell) in table.cells.iter_mut().enumerate() {
        cell.text = format!("{}{}", ["a", "b", "c"][n % 3], n / 3 + 1).into();
    }
    table.at = at(5, 5);
    table
}

/// What the open cells say, row by row, with the size of merged ones.
fn says(table: &Table) -> Vec<String> {
    let rows = table.cells.chunks(table.columns.len());
    let cell = |cell: &Cell| match cell.span {
        (0, 0) => ".".to_owned(),
        (1, 1) => cell.text.to_string(),
        (across, down) => format!("{}:{across}x{down}", cell.text.replace('\n', "+")),
    };
    rows.map(|row| row.iter().map(cell).collect::<Vec<_>>().join(" "))
        .collect()
}

fn set(item: Item, to: Setting) -> Command {
    Command::Set {
        items: vec![on(item)],
        to,
    }
}

fn first(history: &History) -> &Table {
    &history.schematic().sheets[0].tables[0]
}

#[test]
fn rows_and_columns_come_and_go_around_merged_cells() {
    let table = table();
    let one = merged(&table, &[0, 4]);
    assert_eq!(says(&one), ["a1+b1+a2+b2:2x2 . c1", ". . c2", "a3 b3 c3"]);
    // A line through merged cells makes them larger, and one beside them does not.
    let wider = with_line(&one, Along::Columns, 1, 0);
    assert_eq!(says(&wider)[0], "a1+b1+a2+b2:3x2 . . c1");
    assert_eq!(wider.columns.len(), 4);
    let above = with_line(&one, Along::Rows, 0, 0);
    assert_eq!(says(&above)[..2], ["  ", "a1+b1+a2+b2:2x2 . c1"]);
    let below = with_line(&one, Along::Rows, 2, 1);
    assert_eq!(says(&below), ["a1+b1+a2+b2:2x2 . c1", ". . c2", "  ", "a3 b3 c3"]);

    // What merged cells say stays as long as one of them does.
    let gone = |table: &Table, along, lines: &[usize]| without_lines(table, along, &lines.iter().copied().collect());
    let shorter = gone(&one, Along::Rows, &[0]).unwrap();
    assert_eq!(says(&shorter), ["a1+b1+a2+b2:2x1 . c2", "a3 b3 c3"]);
    let single = gone(&shorter, Along::Columns, &[0]).unwrap();
    assert_eq!(says(&single), ["a1\nb1\na2\nb2 c2", "b3 c3"]);
    assert_eq!(
        gone(&one, Along::Rows, &[0, 1]).map(|t| says(&t)).unwrap(),
        ["a3 b3 c3"]
    );
    assert_eq!(gone(&one, Along::Columns, &[0, 1, 2]), None);

    // Merging part of a merged cell takes all of it.
    assert_eq!(
        says(&merged(&one, &[4, 5])),
        ["a1+b1+a2+b2+c1+c2:3x2 . .", ". . .", "a3 b3 c3"]
    );
    assert_eq!(says(&unmerged(&one, &[0])), ["a1\nb1\na2\nb2  c1", "  c2", "a3 b3 c3"]);
    assert_eq!(cells_between(&one, 0, 8), [0, 2, 5, 6, 7, 8]);
    assert_eq!(cells_between(&table, 1, 3), [0, 1, 3, 4]);

    let counted = with_count(&with_count(&table, Along::Rows, 5), Along::Columns, 1);
    assert_eq!(says(&counted), ["a1", "a2", "a3", "", ""]);
    assert_eq!(with_count(&table, Along::Rows, 0).rows.len(), 1);
}

#[test]
fn a_table_is_changed_and_comes_back_from_its_file() {
    let folder = Folder::new("sheet-table");
    let top = folder.0.join("top.kicad_sch");
    std::fs::write(&top, EMPTY).unwrap();
    let blank = load_schematic(&top).unwrap();
    let mut history = History::new(blank.schematic.clone());
    history
        .apply(&Command::Add {
            sheet: 0,
            new: vec![New::Table(merged(&table(), &[7, 8]))],
        })
        .unwrap();
    let (_kept, top) = saved(&top, &blank, history.schematic()).unwrap();
    let loaded = load_schematic(&top).unwrap();
    assert_eq!(loaded.notes, []);
    assert_eq!(
        listed(&loaded.schematic.sheets[0]),
        listed(&history.schematic().sheets[0])
    );

    // One cell, the looks of all, and then rows and columns.
    let mut history = History::new(loaded.schematic.clone());
    let yellow = SchFill::Colour([255, 220, 0, 128]);
    let bold = TextStyle {
        size: (2 * STEP, 2 * STEP),
        bold: true,
        ..style()
    };
    let steps = [
        set(Item::Cell(0, 4), Setting::Text("new \"b2\"\nin two lines".into())),
        set(Item::Cell(0, 0), Setting::Fill(yellow)),
        set(TABLE, Setting::Style(bold)),
    ];
    let same = |history: &History| {
        let (_folder, copy) = saved(&top, &loaded, history.schematic()).unwrap();
        let again = load_schematic(&copy).unwrap();
        assert_eq!(again.notes, []);
        assert_eq!(
            listed(&again.schematic.sheets[0]),
            listed(&history.schematic().sheets[0])
        );
        std::fs::read_to_string(copy).unwrap()
    };
    for step in steps {
        history.apply(&step).unwrap();
        same(&history);
    }
    assert!(first(&history).cells.iter().all(|cell| cell.style.bold));

    let mut other = with_line(first(&history), Along::Rows, 1, 1);
    other.cells[3].text = "fresh".into();
    other = without_lines(&other, Along::Columns, &BTreeSet::from([2])).unwrap();
    other.shown.rows = false;
    other.separators.width = 2 * STEP;
    history.apply(&set(TABLE, Setting::Table(Box::new(other)))).unwrap();
    let text = same(&history);
    // Cells that stay keep their names, and all names differ.
    let names = |text: &str| -> Vec<String> {
        let names = text.split("(uuid \"").skip(1);
        names.map(|rest| rest.split('"').next().unwrap().to_owned()).collect()
    };
    let (before, after) = (names(&std::fs::read_to_string(&top).unwrap()), names(&text));
    assert_eq!(after.iter().collect::<BTreeSet<_>>().len(), after.len());
    assert_eq!(after.iter().filter(|name| !before.contains(name)).count(), 2);

    // A copy has names of its own.
    let copy = Clipboard::copy(history.schematic(), 0, &[on(TABLE)]).unwrap();
    history
        .apply(&Command::Paste {
            clipboard: copy.into(),
            sheet: 0,
            by: at(0, 40),
            references: References::Next,
        })
        .unwrap();
    let after = names(&same(&history));
    assert_eq!(after.iter().collect::<BTreeSet<_>>().len(), after.len());
    history.apply(&Command::Delete { items: vec![on(TABLE)] }).unwrap();
    same(&history);

    while history.undo().is_some() {}
    assert_eq!(history.schematic().sheets[0].tables, loaded.schematic.sheets[0].tables);
}

#[test]
fn a_table_turns_about_its_middle_and_its_lines_are_dragged() {
    let mut small = Small::default();
    small.0.tables = vec![table()].into();
    let mut history = small.open();
    let turn = Command::Turn {
        items: vec![on(TABLE)],
        clockwise: false,
        about: Pivot::Point(at(20, 8)),
        wires: Wires::Leave,
    };
    let old = first(&history).clone();
    assert_eq!(old.area(), Rect::around([at(5, 5), at(35, 11)]));
    history.apply(&turn).unwrap();
    let turned = first(&history).clone();
    assert_eq!((turned.upright, turned.at), (true, at(17, 23)));
    assert_eq!(turned.area(), Rect::around([at(17, 23), at(23, -7)]));
    // Its first row is on the left now and reads upwards.
    assert_eq!(turned.cell_area(1), Rect::around([at(17, 13), at(19, 3)]));
    assert_eq!(turned.cell_at(at(18, 12)), Some(1));

    let sheet = &history.schematic().sheets[0];
    let grips = drawing_grips(sheet, TABLE);
    assert_eq!(grips.len(), 6);
    assert_eq!(grips[0], Grip::Corner(at(17, 13)));
    let wider = drag_drawing(sheet, TABLE, grips[0], at(17, 10)).unwrap();
    history.apply(&set(TABLE, wider)).unwrap();
    assert_eq!(first(&history).columns, [13 * STEP, 10 * STEP, 10 * STEP]);
    // A line stops before the one in front of it.
    let sheet = &history.schematic().sheets[0];
    let grip = Grip::Corner(at(19, 23));
    let flat = drag_drawing(sheet, TABLE, grip, at(0, 0)).unwrap();
    history.apply(&set(TABLE, flat)).unwrap();
    assert_eq!(first(&history).rows[0], 500_000);

    history.undo().unwrap();
    history.undo().unwrap();
    history.apply(&turn).unwrap();
    assert_eq!(first(&history), &old);
}

#[test]
fn a_selected_cell_follows_its_table_and_bad_tables_are_refused() {
    let mut small = Small::default();
    small.0.tables = vec![table()].into();
    let mut history = small.open();
    // On a sheet from no file the cells have no numbers until something is changed.
    let numbered = first(&history).clone();
    history.apply(&set(TABLE, Setting::Table(Box::new(numbered)))).unwrap();
    let more = with_line(first(&history), Along::Rows, 0, 0);
    let done = history.apply(&set(TABLE, Setting::Table(Box::new(more)))).unwrap();
    let after = done.change.follow(on(Item::Cell(0, 4)));
    assert_eq!(after, Some(on(Item::Cell(0, 7))));
    assert_eq!(&*first(&history).cells[7].text, "b2");
    let less = without_lines(first(&history), Along::Columns, &BTreeSet::from([1])).unwrap();
    let done = history.apply(&set(TABLE, Setting::Table(Box::new(less)))).unwrap();
    assert_eq!(done.change.follow(on(Item::Cell(0, 7))), None);

    // Delete empties a cell, and leaves the table.
    history
        .apply(&Command::Delete {
            items: vec![on(Item::Cell(0, 2))],
        })
        .unwrap();
    assert_eq!(says(first(&history)), [" ", " c1", "a2 c2", "a3 c3"]);

    // Moving a cell moves its table.
    let from = first(&history).at;
    history.apply(&super::small::drag(&[Item::Cell(0, 1)], 2, 0)).unwrap();
    assert_eq!(first(&history).at, from + at(2, 0));

    let refused = |change: &dyn Fn(&mut Table)| {
        let mut table = first(&history).clone();
        change(&mut table);
        set(TABLE, Setting::Table(Box::new(table)))
            .on(history.schematic())
            .is_err()
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|table| table.rows[0] = 1000));
    assert!(refused(&|table| table.cells.truncate(3)));
    assert!(refused(&|table| (table.rows, table.cells) = (vec![], vec![])));
    assert!(refused(&|table| table.border.width = -1));
    assert!(refused(&|table| table.cells[0].style.size.1 = 0));
}
