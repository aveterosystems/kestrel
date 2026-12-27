//! Tables on a sheet: placing them, typing in their cells, their rows, columns and lines, and saving.

use ecad_model::{MM, Table};

use super::*;

/// A project with a table of three rows and columns from (127, 50.8) to (203.2, 66.04).
fn with_table<'a>(project: &Project, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = window(project, cx);
    cx.update(|window, _| window.activate_window());
    see_free_space(&view, cx);
    run(&view, cx, "table");
    click(&view, cx, (127., 50.8));
    (view, cx)
}

fn table(view: &Entity<Workspace>, cx: &VisualTestContext) -> Table {
    sheet(view, cx).tables[0].clone()
}

/// What the cells say, by rows. Covered ones are left out.
fn says(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<Vec<String>> {
    let table = table(view, cx);
    let rows = table.cells.chunks(table.columns.len());
    let open = |row: &[ecad_model::Cell]| {
        let open = row.iter().filter(|cell| !cell.is_covered());
        open.map(|cell| cell.text.to_string()).collect()
    };
    rows.map(open).collect()
}

fn size_of(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, usize) {
    let table = table(view, cx);
    (table.rows.len(), table.columns.len())
}

fn choose(view: &Entity<Workspace>, cx: &mut VisualTestContext, at: (f64, f64), line: &'static str) {
    hover(view, cx, at);
    right_click(view, cx, at);
    click_on(cx, line);
}

#[gpui::test]
fn a_new_table_is_set_before_it_is_put_down(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    see_free_space(&view, cx);
    run(&view, cx, "table");
    hover(&view, cx, (150., 70.));
    fill(cx, "box Table columns", "2");
    fill(cx, "box Table rows", "4");
    fill(cx, "box Column width", "20");
    fill(cx, "box Table rows", "201");
    press(cx, "escape");
    click_on(cx, "lines Header");
    assert_eq!(steps(&view, cx), 0);
    click(&view, cx, (127., 50.8));
    assert_eq!(said(&view, cx), "Placed the table. Double-click a cell to type.");
    let made = table(&view, cx);
    assert_eq!((size_of(&view, cx), steps(&view, cx)), ((4, 2), 1));
    assert_eq!(
        (millimetres(made.at), &made.columns[..]),
        ((127., 50.8), &[20 * MM, 20 * MM][..])
    );
    assert!(!made.shown.header && made.shown.outside);
    assert_eq!(selected(&view, cx), [Item::Table(0)]);
}

#[gpui::test]
fn cells_are_typed_in_one_after_the_other(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = with_table(&project, cx);
    double_click(&view, cx, (130., 53.));
    cx.simulate_input("Rail");
    press(cx, "tab");
    cx.simulate_input("Volts");
    press(cx, "tab tab");
    cx.simulate_input("5V");
    press(cx, "shift-tab");
    enter(cx, "Amps");
    let first = ["Rail", "Volts", "Amps"].map(String::from).to_vec();
    assert_eq!(
        says(&view, cx)[..2],
        [first.clone(), ["5V", "", ""].map(String::from).to_vec()]
    );
    assert_eq!((steps(&view, cx), selected(&view, cx)), (5, vec![Item::Cell(0, 2)]));

    // The arrow keys go from cell to cell, and Enter types in one.
    press(cx, "down left left left");
    assert_eq!(selected(&view, cx), [Item::Cell(0, 3)]);
    press(cx, "enter");
    enter(cx, "3V3");
    press(cx, "enter");
    press(cx, ALL);
    press(cx, "backspace enter");
    assert_eq!(says(&view, cx)[1][0], "");
    run(&view, cx, "undo");
    assert_eq!(says(&view, cx)[1][0], "3V3");

    // Delete empties a cell. The table goes when it is selected as a whole.
    press(cx, "delete");
    assert_eq!(says(&view, cx)[..2], [first, vec![String::new(); 3]]);
    press(cx, "escape escape");
    click(&view, cx, (130., 53.));
    assert_eq!(selected(&view, cx), [Item::Table(0)]);
    press(cx, "delete");
    assert!(sheet(&view, cx).tables.is_empty());
}

#[gpui::test]
fn rows_and_columns_come_and_go_and_cells_merge(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = with_table(&project, cx);
    choose(&view, cx, (130., 53.), "line Insert row above");
    choose(&view, cx, (130., 53.), "line Insert column after");
    assert_eq!(size_of(&view, cx), (4, 4));

    // A click in the selected table takes a cell, and Shift another one with it.
    click(&view, cx, (130., 53.));
    assert_eq!(selected(&view, cx), [Item::Cell(0, 0)]);
    click_with(&view, cx, (155., 53.), SHIFT);
    assert_eq!(selected(&view, cx), [Item::Cell(0, 0), Item::Cell(0, 1)]);
    choose(&view, cx, (130., 53.), "line Merge cells");
    assert_eq!(table(&view, cx).cells[0].span, (2, 1));
    assert_eq!(selected(&view, cx), [Item::Cell(0, 0)], "one cell from here on");
    choose(&view, cx, (155., 53.), "line Unmerge cells");
    assert_eq!(table(&view, cx).cells[0].span, (1, 1));
    choose(&view, cx, (130., 53.), "line Delete row");
    assert_eq!(size_of(&view, cx), (3, 4));

    // The last row can't go.
    fill(cx, "box Table rows", "1");
    let before = steps(&view, cx);
    press(cx, "escape escape");
    click(&view, cx, (130., 53.));
    choose(&view, cx, (130., 53.), "line Delete row");
    assert_eq!(said(&view, cx), "That is all of the table. Delete the table itself.");
    assert_eq!((size_of(&view, cx), steps(&view, cx)), ((1, 4), before));
}

#[gpui::test]
fn a_table_is_dragged_by_its_lines_moved_and_saved(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = with_table(&project, cx);
    double_click(&view, cx, (130., 53.));
    enter(cx, "Rail");
    press(cx, "escape escape");
    click(&view, cx, (140., 53.));

    // The line after the first column, and then all of it.
    drag(&view, cx, &[(152.4, 50.8), (156., 50.8), (165.1, 50.8)], NONE);
    let_go(cx);
    assert_eq!(table(&view, cx).columns[0], mm(38.1));
    drag(&view, cx, &[(135., 53.), (140., 58.), (135., 65.7)], NONE);
    let_go(cx);
    assert_eq!(millimetres(table(&view, cx).at), (127., 63.5));
    press(cx, "space");
    assert!(table(&view, cx).upright);
    run(&view, cx, "save");
    let (saved, made) = (project.saved().sheets[0].tables[0].clone(), table(&view, cx));
    assert_eq!((saved.area(), &saved.columns), (made.area(), &made.columns));
    assert_eq!((&saved.cells[0].text, saved.upright), (&"Rail".into(), true));
    for _ in 0..5 {
        run(&view, cx, "undo");
    }
    assert!(sheet(&view, cx).tables.is_empty());
}
