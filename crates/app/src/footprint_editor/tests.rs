use ecad_edit::footprint::Item;
use ecad_kicad::parse_footprint;
use ecad_model::{Board, Point, Schematic, mm};
use ecad_parts::plain_layers;
use gpui::TestAppContext;

use crate::{
    design::Design,
    workspace::{View, tests::open},
};

fn empty() -> Design {
    Design::new(Board::default(), Schematic::default())
}

/// A footprint made in the editor has its pads numbered on, its drawings on the chosen layer with KiCad's width, a
/// way back for each step, the findings of its checks, and a file KiCad's reader takes under the name it was given.
#[gpui::test]
fn a_new_footprint_is_drawn_checked_and_saved(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| this.run("newfp", window, cx));
    view.update_in(cx, |this, window, cx| {
        assert_eq!(this.view, View::Footprint);
        this.run("fp-pad", window, cx);
        this.footprint_tool_clicked(Point::mm(-1., 0.), false, cx);
        this.footprint_tool_clicked(Point::mm(1., 0.), false, cx);
        this.run("fp-line", window, cx);
        this.footprint_tool_clicked(Point::mm(-2., -2.), false, cx);
        this.footprint_tool_clicked(Point::mm(2., -2.), false, cx);
        this.footprint_escape(cx);
        let f = this.footprint.open.as_ref().unwrap().history.footprint().clone();
        let numbers: Vec<_> = f.pads.iter().map(|p| &*p.number).collect();
        assert_eq!(numbers, ["1", "2"]);
        assert_eq!((f.shapes.len(), f.shapes[0].width), (1, mm(0.12)));
        assert_eq!(&*plain_layers()[f.shapes[0].layer.0 as usize].name, "F.SilkS");
        this.run("undo", window, cx);
        assert!(
            this.footprint
                .open
                .as_ref()
                .unwrap()
                .history
                .footprint()
                .shapes
                .is_empty()
        );
        this.run("redo", window, cx);
    });
    cx.run_until_parked();
    let path = std::env::temp_dir()
        .join(format!("ecad-footprint-{}", std::process::id()))
        .join("Two_pads");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    view.update_in(cx, |this, window, cx| {
        let editor = this.footprint.open.as_ref().unwrap();
        let found: Vec<_> = editor.findings.iter().map(|f| f.text.as_str()).collect();
        assert!(found.contains(&"There is no courtyard on F.CrtYd."), "{found:?}");
        this.save_footprint_to(path.clone(), None, window, cx);
    });
    cx.run_until_parked();
    let file = path.with_extension("kicad_mod");
    let text = std::fs::read(&file).unwrap();
    let read = parse_footprint(text, &file, &plain_layers()).unwrap().footprint;
    assert_eq!((&*read.library, read.pads.len(), read.shapes.len()), ("Two_pads", 2, 1));
    assert_eq!(read.value(), "Two_pads");
    view.update(cx, |this, _| {
        assert!(!this.footprint.open.as_ref().unwrap().has_changes())
    });
    std::fs::remove_dir_all(file.parent().unwrap()).ok();
}

/// Commands of the board are refused while the footprint is in front, and those of the footprint say why they wait.
#[gpui::test]
fn the_board_is_left_alone_while_a_footprint_is_edited(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| this.run("newfp", window, cx));
    view.update_in(cx, |this, window, cx| {
        let parts = this.design.board.footprints.len();
        assert!(!this.is_available("via") && !this.is_available("delete"));
        assert_eq!(this.why_not("delete").as_deref(), Some("Select something first."));
        this.run("all", window, cx);
        this.run("delete", window, cx);
        assert_eq!(this.design.board.footprints.len(), parts);
        // A new footprint has only its two fields, which stay.
        let f = this.footprint.open.as_ref().unwrap().history.footprint().clone();
        assert_eq!(f.properties.len(), 4);
    });
}

/// The arrows move what is selected by a step of the grid, and ten steps with Shift.
#[gpui::test]
fn the_arrows_move_the_selection_on_the_grid(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| this.run("newfp", window, cx));
    view.update_in(cx, |this, window, cx| {
        this.run("fp-pad", window, cx);
        this.footprint_tool_clicked(Point::ZERO, false, cx);
        this.run("select", window, cx);
        this.footprint.open.as_mut().unwrap().selection = vec![Item::Pad(0)];
        let step = this.grid_step();
        assert!(this.footprint_key("Right", cx) && this.footprint_key("Shift+Down", cx));
        let at = this.footprint.open.as_ref().unwrap().history.footprint().pads[0].at;
        assert_eq!(at, Point::new(step, 10 * step));
    });
}

/// A footprint opened with no project still has its tools and properties beside it, and its pad numbers are written
/// while a drawing layer is chosen, as they are only over the active copper.
#[gpui::test]
fn a_footprint_alone_has_its_panels_and_pad_numbers(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| this.run("newfp", window, cx));
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert!(this.has_nothing_open() && !this.frame.panels.is_empty());
        let editor = this.footprint.open.as_deref().unwrap();
        let layers = editor.history.layers();
        assert_eq!(&*layers[editor.layer.0 as usize].name, "F.SilkS");
        let look = this.footprint_look(editor, cx);
        assert_eq!(&*layers[look.active.0 as usize].name, "F.Cu");
    });
}

const SMALL: &str = r#"(footprint "Small" (version 20260206) (generator "pcbnew") (layer "F.Cu")
    (property "Reference" "REF**" (at 0 -2 0) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
    (property "Value" "A_value_far_longer_than_the_footprint_itself" (at 0 2 0) (layer "F.Fab")
        (effects (font (size 1 1) (thickness 0.15))))
    (fp_text user "${REFERENCE}" (at 0 0 0) (layer "F.Fab") (effects (font (size 0.5 0.5) (thickness 0.08))))
    (fp_line (start -9 0) (end 9 0) (stroke (width 0.1) (type solid)) (layer "F.Fab"))
    (fp_rect (start -1 -1) (end 1 1) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))
    (pad "1" smd rect (at 0 0) (size 0.5 0.5) (layers "F.Cu")))"#;

/// The footprint's texts are drawn with it, so `${REFERENCE}` says REF** as in KiCad, and the first view is its pads
/// and courtyard, whatever its drawings and texts reach.
#[test]
fn texts_say_the_reference_and_the_view_is_of_the_courtyard() {
    let layers = plain_layers();
    let f = parse_footprint(SMALL.into(), "Small.kicad_mod".as_ref(), &layers)
        .unwrap()
        .footprint;
    let board = super::picture::board_of(&f, std::sync::Arc::new(layers.clone()));
    let part = &board.footprints[0];
    let t = &part.texts[0];
    assert_eq!(ecad_text::fill_in(&t.text, t.layer, Some(part), &board).text, "REF**");
    let area = super::picture::extent(&f, &layers);
    assert_eq!((area.min, area.max), (Point::mm(-2.5, -2.5), Point::mm(2.5, 2.5)));
}

/// In the footprint editor the browser lists what the footprint holds, without sheets, and a row selects its thing.
#[gpui::test]
fn the_browser_lists_what_the_footprint_holds(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.browser.list = crate::panels::browse::BrowseList::Sheets;
        this.run("newfp", window, cx);
        this.run("fp-pad", window, cx);
        this.footprint_tool_clicked(Point::ZERO, false, cx);
        this.run("select", window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        use crate::panels::browse::{BrowseKind, BrowseList};
        assert_eq!(
            (this.browser.kind, this.browser.list),
            (BrowseKind::Footprint, BrowseList::Design)
        );
        let rows = this.footprint_rows();
        assert_eq!(this.browser.rows.len(), rows.len());
        assert_eq!(this.footprint_row_text(rows[0]), Some(("Pad 1".into(), "SMD".into())));
        this.choose_footprint_row(rows[1], false, cx);
        assert_eq!(this.footprint.open.as_ref().unwrap().selection, [rows[1]]);
        this.footprint.open.as_mut().unwrap().saved = this.footprint.open.as_ref().unwrap().history.version();
        this.run("fp-close", window, cx);
        assert_eq!(this.browser.kind, BrowseKind::Parts);
    });
}
