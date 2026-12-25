use ecad_fab::Column;
use ecad_model::Point;

use super::{
    super::{
        choices::{Origin, Vias},
        unread,
    },
    *,
};

#[gpui::test]
fn only_the_files_that_are_chosen_are_made(cx: &mut TestAppContext) {
    let here = Folder::new("some");
    let (view, cx) = shown(here.design(SMALL), cx);
    click("Gerber X2 and drill files", cx);
    click("Pick and place", cx);
    click("Export files", cx);
    assert_eq!(names(&here.at("fab")), ["small-parts.csv"]);
    click("Done", cx);
    cx.simulate_keystrokes("f f");
    // What was chosen is still so.
    click("Bill of materials", cx);
    click("Export files", cx);
    view.update(cx, |this, _| {
        assert_eq!(this.export.note.as_deref(), Some("Choose at least one kind of file."));
    });
}

#[gpui::test]
fn what_makers_ask_for_is_folded_away_and_changes_the_files(cx: &mut TestAppContext) {
    let here = Folder::new("more");
    let board = SMALL.replace("(pad_to_mask_clearance 0)", "(aux_axis_origin 100 120)");
    let (view, cx) = shown(here.design(&board), cx);
    let options = |this: &Workspace| {
        let export = &this.settings.export;
        let list = this.settings.bom.now.choice();
        export.options(&this.design, this.export.without, list, vec![])
    };
    let layer = |name: &'static str| move |this: &Workspace| this.design.board.layer(name).unwrap();
    view.update(cx, |this, _| {
        assert!(this.closed_sections.contains("More choices"));
        assert_eq!(options(this).origin, Point::mm(100., 120.));
    });
    click("More choices", cx);
    cx.run_until_parked();
    for name in [
        "0, 0",
        "Open",
        "F.Paste",
        "F.Fab",
        "Keep silkscreen off mask openings",
        "Purchasing",
        "Description",
    ] {
        click(name, cx);
    }
    view.update(cx, |this, _| {
        let options = options(this);
        assert_eq!(options.origin, Point::ZERO);
        assert!(!options.tent_top && !options.tent_bottom && options.cut_silk);
        assert!(!options.layers.contains(layer("F.Paste")(this)));
        assert!(options.layers.contains(layer("F.Fab")(this)));
        // The file has the columns of the table on screen.
        assert!(options.list.columns.contains(&Column::Property("MPN".into())) && !options.list.not_fitted);
        assert!(!options.list.columns.contains(&Column::Description));
        assert_eq!(options.list, this.settings.bom.now.choice());
        let choices = &this.settings.export;
        assert_eq!((choices.origin, choices.vias), (Origin::Zero, Vias::Open));
    });
    // No other board goes out without a layer its maker needs.
    let again = here.design(&board);
    view.update(cx, |this, cx| {
        this.set_design(again, None, cx);
        assert!(options(this).layers.contains(layer("F.Paste")(this)));
        assert!(options(this).layers.contains(layer("F.Fab")(this)));
    });
}

#[test]
fn what_was_not_read_is_told_in_plain_words() {
    let here = Folder::new("unread");
    let extra = "(barcode (layer \"F.SilkS\")) (group \"a\") (from_kicad_12 1))";
    let end = SMALL.trim_end().strip_suffix(')').unwrap();
    let words = unread::of(&here.design(&format!("{end} {extra}")));
    assert!(words.iter().any(|w| w.starts_with("barcodes")), "{words:?}");
    assert!(
        words
            .iter()
            .any(|w| w.starts_with("“from_kicad_12”, which is not known here")),
        "{words:?}"
    );
    assert!(!words.iter().any(|w| w.contains("group")), "{words:?}");
}
