use std::sync::Arc;

use ecad_fab::Column;
use ecad_model::Property;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;

use super::{BomSettings, ColumnSet};
use crate::{
    design::Design,
    settings::Settings,
    workspace::{Workspace, tests::open},
};

fn own(name: &str) -> Column {
    Column::Property(name.to_owned())
}

/// The example, with a maker's number on its resistors and one capacitor that is not fitted.
fn design() -> Design {
    let mut design = crate::example::design();
    for part in Arc::make_mut(&mut design.board.footprints) {
        let part = Arc::make_mut(part);
        if part.reference().starts_with('R') {
            let (name, value) = ("Mfr. Part #".into(), format!("RC-{}", part.value()).into());
            part.properties.push(Property {
                name,
                value,
                text: None,
            });
        }
        part.flags.do_not_fit = part.reference() == "C1";
    }
    design
}

fn shown(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(1200.)));
    view.update_in(cx, |this, window, cx| this.run("bom", window, cx));
    cx.run_until_parked();
    (view, cx)
}

fn titles(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    view.update(cx, |this, _| {
        this.bom.list.columns.iter().map(|c| c.title.clone()).collect()
    })
}

/// Drags from the middle of one thing by so much.
fn drag(name: &'static str, by: f32, cx: &mut VisualTestContext) {
    let from = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is not shown"))
        .center();
    let none = Modifiers::default();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    for part in [0.5, 1.] {
        cx.simulate_mouse_move(from + point(px(by * part), px(0.)), MouseButton::Left, none);
    }
    cx.simulate_mouse_up(from + point(px(by), px(0.)), MouseButton::Left, none);
    cx.run_until_parked();
}

#[test]
fn columns_move_hide_and_sort() {
    let mut set = ColumnSet::new([Column::Quantity, Column::Value, own("MPN")], true);
    let order = |set: &ColumnSet| set.choice().columns;
    set.move_before(&own("MPN"), Some(&Column::Quantity));
    assert_eq!(order(&set), [own("MPN"), Column::Quantity, Column::Value]);
    set.move_before(&own("MPN"), None);
    set.move_before(&Column::Value, Some(&Column::Value));
    set.show(Column::Value);
    assert_eq!(order(&set), [Column::Quantity, Column::Value, own("MPN")]);
    set.sort_by(&Column::Value);
    assert_eq!(set.sort, Some((Column::Value, false)));
    set.sort_by(&Column::Value);
    assert_eq!(set.sort, Some((Column::Value, true)));
    set.resize(&Column::Value, Some(1.));
    assert!(set.width(&Column::Value) > 20.);
    set.resize(&Column::Value, None);
    assert_eq!(set.width(&Column::Value), 150.);
}

#[test]
fn damaged_presets_cost_only_themselves() {
    let read = |value| Settings::read(&json!({ "bom": value })).bom;
    let usual = BomSettings::default();
    for bad in [
        json!(4),
        json!({"now": {}}),
        json!({"now": {"columns": []}}),
        json!({"now": {"columns": [9]}}),
    ] {
        assert_eq!(read(bad), usual);
    }
    let some = read(json!({
        "now": {
            "columns": [
                {"column": "value", "width": 1e9},
                {"column": "from_the_future"},
                {"column": {"property": "MPN"}},
                {"column": "value"},
            ],
            "not_fitted": "perhaps",
            "sort": ["value", true],
        },
        "own": {"Mine": {"columns": [{"column": "quantity"}]}, "Bad": 3, "standard": {"columns": [{"column": "value"}]}},
    }));
    assert_eq!(some.now.choice().columns, [Column::Value, own("MPN")]);
    assert_eq!(
        (some.now.not_fitted, some.now.sort.clone()),
        (true, Some((Column::Value, true)))
    );
    assert!(some.now.width(&Column::Value) < 1000.);
    // Nobody can put another set behind the name of one that comes with the app.
    assert_eq!(some.own.keys().collect::<Vec<_>>(), ["Mine"]);
}

#[gpui::test]
fn the_table_shows_what_the_list_says(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    assert_eq!(
        titles(&view, cx),
        ["Quantity", "References", "Value", "Footprint", "Description"]
    );
    view.update_in(cx, |this, window, cx| {
        let parts: usize = this.bom.list.lines.iter().map(|line| line.parts.len()).sum();
        assert_eq!(parts, this.design.facts.part_list.len());
        let apart = this.bom.list.lines.iter().find(|line| !line.fitted).unwrap();
        assert_eq!(apart.references, ["C1"]);
        this.use_preset("Purchasing", cx);
        this.show_table(crate::layout::TableTab::Parts, window, cx);
    });
    cx.run_until_parked();
    // The name that the project gives it, and nothing for the suppliers it does not name.
    let purchasing = [
        "Quantity",
        "Value",
        "Footprint",
        "Mfr. Part #",
        "Description",
        "References",
    ];
    assert_eq!(titles(&view, cx), purchasing);
    view.update(cx, |this, cx| {
        assert!(this.bom.list.lines.iter().all(|line| line.fitted));
        this.turn_column(&own("Mfr. Part #"), cx);
        this.list_parts();
    });
    assert!(!titles(&view, cx).contains(&"Mfr. Part #".to_owned()));
}

#[gpui::test]
fn a_filter_looks_in_the_columns_on_show(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    let rows = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.update(cx, |this, _| this.tables.rows.len())
    };
    let all = rows(cx);
    view.update(cx, |this, cx| {
        this.filter_table("rc-".into());
        cx.notify();
    });
    assert_eq!(rows(cx), 0);
    view.update(cx, |this, cx| this.turn_column(&own("Mfr. Part #"), cx));
    let some = rows(cx);
    assert!(some > 0 && some < all, "{some} of {all}");
    // The table that is saved has the same columns and rows.
    let csv = view.read_with(cx, |this, _| this.table_csv()).expect("a table is open");
    let titles = "Quantity,References,Value,Footprint,Description,\"Mfr. Part #\"";
    assert!(csv.starts_with(titles), "{csv}");
    assert_eq!(csv.lines().count(), 1 + some);
}

#[gpui::test]
fn titles_are_dragged_to_move_and_resize_columns(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    drag("title 0", 420., cx);
    assert_eq!(
        titles(&view, cx),
        ["References", "Value", "Quantity", "Footprint", "Description"]
    );
    let width =
        |cx: &mut VisualTestContext| view.update(cx, |this, _| this.settings.bom.now.width(&Column::References));
    let was = width(cx);
    drag("edge 0", 60., cx);
    assert_eq!(width(cx), was + 60.);
    // A click still sorts.
    let title = cx.debug_bounds("title 1").unwrap().center();
    cx.simulate_click(title, Modifiers::default());
    view.update(cx, |this, _| {
        assert_eq!(this.settings.bom.now.sort, Some((Column::Value, false)))
    });
}

#[gpui::test]
fn presets_are_saved_renamed_deleted_and_kept(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    let file = std::env::temp_dir().join(format!("ecad-presets-{}.json", std::process::id()));
    let name = |view: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext| {
        view.update_in(cx, |this, window, cx| {
            this.inputs
                .preset
                .update(cx, |input, cx| input.set_value(name.to_owned(), window, cx));
            this.save_preset(window, cx);
        });
    };
    view.update_in(cx, |this, window, cx| {
        this.use_preset("Assembly", cx);
        this.change_columns(cx, |set| set.show(own("MPN")));
        this.open_columns(None, window, cx);
    });
    cx.run_until_parked();
    name(&view, "Mine", cx);
    name(&view, "purchasing", cx);
    view.update_in(cx, |this, window, cx| {
        // The name of one that comes with the app is not to be had.
        assert_eq!(this.settings.bom.own.len(), 1);
        this.use_preset("Standard", cx);
        assert_eq!(this.settings.bom.name(), Some("Standard"));
        this.rename_preset("Mine".into(), window, cx);
    });
    name(&view, "Build", cx);
    view.update_in(cx, |this, window, cx| {
        this.use_preset("Build", cx);
        assert_eq!(this.settings.bom.name(), Some("Build"));
        this.settings.save(&file).unwrap();
        let (again, note) = Settings::load(&file);
        assert_eq!((&again.bom, note), (&this.settings.bom, None));
        std::fs::remove_file(&file).unwrap();
        // A name that another one has is not taken from it.
        this.settings
            .bom
            .own
            .insert("Other".into(), ColumnSet::new([Column::Value], true));
        this.rename_preset("Build".into(), window, cx);
    });
    name(&view, "Other", cx);
    view.update(cx, |this, cx| {
        assert_eq!(this.settings.bom.own.len(), 2);
        this.delete_preset("Build", cx);
        assert_eq!(this.settings.bom.own.keys().collect::<Vec<_>>(), ["Other"]);
    });
}

#[gpui::test]
fn lines_in_doubt_are_counted_listed_and_told_on_export(cx: &mut TestAppContext) {
    let (view, cx) = shown(cx);
    let (all, in_doubt) = view.update(cx, |this, _| (this.bom.list.lines.len(), this.bom.review.doubts.len()));
    // Only the resistors have a number.
    assert!(in_doubt > 0 && in_doubt < all, "{in_doubt} of {all}");
    let button = cx.debug_bounds("doubts").unwrap().center();
    cx.simulate_click(button, Modifiers::default());
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert_eq!(this.tables.rows.len(), in_doubt);
        let table = this.table(&this.design, crate::layout::TableTab::Parts);
        assert_eq!(table.columns()[0].title, "To check");
        assert_eq!(table.cell(this.tables.rows[0] as usize, 0).text, "No part number.");
        this.bom.only_doubts = false;
        // It is said while a board is built as well, where the table has no marks.
        this.run("assemble", window, cx);
        assert!(this.bom.review.doubts.is_empty());
        this.run("export", window, cx);
    });
    cx.run_until_parked();
    let lead = cx
        .debug_bounds("lead See lines")
        .expect("it is said before files are made")
        .center();
    cx.simulate_click(lead, Modifiers::default());
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(this.assembly.is_none());
        assert_eq!(this.tables.rows.len(), in_doubt);
    });
}

#[gpui::test]
fn a_design_without_part_numbers_has_a_note_and_no_marks(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| this.run("bom", window, cx));
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(this.bom.review.has_no_numbers);
        assert!(this.bom.review.doubts.is_empty(), "{:?}", this.bom.review.doubts);
    });
}
