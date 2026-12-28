//! Whole documents from the public interface: stopping, pages and links.

use std::sync::Arc;

use ecad_fab::{Options, Program, Progress};
use ecad_model::{
    Board, ChildSheet, HAlign, Label, LabelKind, LineStyle, NetSettings, Point, Schematic, Sheet, SheetInstance,
    TextStyle, VAlign, Wire, WireKind,
};
use ecad_nets::Nets;
use ecad_pdf::{About, BoardLook, SheetLook, board, schematic};
use ecad_render::{SheetStyle, SheetTheme};

fn about() -> About {
    About {
        title: "test".into(),
        creator: "test".into(),
    }
}

/// A top sheet with one child sheet, whose box leads to its page.
fn two_sheets() -> Schematic {
    let child = ChildSheet {
        border: None,
        fill: None,
        uuid: "b".into(),
        name: "Power".into(),
        file: "power.kicad_sch".into(),
        at: Point::mm(50.0, 50.0),
        size: (20_000_000, 10_000_000),
        pins: vec![],
        in_bom: true,
        on_board: true,
        do_not_fit: false,
        properties: vec![],
        src: Default::default(),
    };
    let top = Sheet {
        children: Arc::new(vec![child]),
        ..Default::default()
    };
    let use_of = |sheet, parent, name: &str, path: &str, page: &str| SheetInstance {
        sheet,
        parent,
        name: name.into(),
        path: path.into(),
        page: page.into(),
    };
    Schematic {
        sheets: Arc::new(vec![Arc::new(top), Arc::new(Sheet::default())]),
        instances: Arc::new(vec![
            use_of(0, None, "top", "/a", "1"),
            use_of(1, Some(0), "Power", "/a/b", "2"),
        ]),
        ..Schematic::default()
    }
}

fn look() -> SheetLook {
    SheetLook {
        style: SheetStyle::default(),
        theme: None,
    }
}

#[test]
fn a_schematic_has_a_page_for_each_sheet_and_a_link_to_the_child() {
    let sheets = two_sheets();
    let nets = Arc::new(Nets::build(&sheets));
    let progress = Progress::default();
    progress.begin(2);
    let pdf = schematic(&sheets, &nets, &look(), &about(), &progress);
    let pdf = pdf.expect("not stopped").expect("a PDF");
    assert!(pdf.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&pdf);
    let pages = text.matches("/Type/Page/").count();
    assert_eq!(pages, 2);
    assert_eq!(text.matches("/Subtype/Link").count(), 1);
    assert_eq!(progress.fraction(), 1.0);
}

#[test]
fn net_colours_are_only_in_a_pdf_in_colour() {
    let mut sheets = two_sheets();
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut sheets.sheets)[0]);
    sheet.wires = Arc::new(vec![Wire {
        kind: WireKind::Wire,
        start: Point::mm(20.0, 20.0),
        end: Point::mm(40.0, 20.0),
        width: 0,
        style: LineStyle::Solid,
        colour: None,
        src: Default::default(),
    }]);
    sheet.labels = Arc::new(vec![Label {
        kind: LabelKind::Local,
        text: "CLK".into(),
        at: Point::mm(20.0, 20.0),
        angle: 0.0,
        style: TextStyle {
            size: (1_270_000, 1_270_000),
            thickness: None,
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Left,
            v: VAlign::Bottom,
            face: None,
        },
        properties: vec![],
        src: Default::default(),
    }]);
    let nets = Arc::new(Nets::build(&sheets));
    let colours = NetSettings {
        colours: [("/CLK".into(), 0xf07a26)].into(),
        ..Default::default()
    };
    let pdf = |colours: Option<&NetSettings>, theme: Option<SheetTheme>| {
        let mut look = look();
        look.style.net_colours = colours.cloned().map(Arc::new);
        look.theme = theme;
        let made = schematic(&sheets, &nets, &look, &about(), &Progress::default());
        made.expect("not stopped").expect("a PDF")
    };
    let light = Some(SheetTheme::light());
    assert!(pdf(Some(&colours), light.clone()) != pdf(None, light));
    assert!(pdf(Some(&colours), None) == pdf(None, None));
}

#[test]
fn pictures_are_in_the_pdf_also_in_black_and_white() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../kicad/tests/files/picture.kicad_sch");
    let sheets = ecad_kicad::load_schematic(file.as_ref()).unwrap().schematic;
    let nets = Arc::new(Nets::build(&sheets));
    for theme in [None, Some(SheetTheme::light())] {
        let look = SheetLook { theme, ..look() };
        let pdf = schematic(&sheets, &nets, &look, &about(), &Progress::default());
        let pdf = pdf.expect("not stopped").expect("a PDF");
        assert_eq!(String::from_utf8_lossy(&pdf).matches("/Subtype/Image").count(), 1);
    }
}

#[test]
fn stopped_work_gives_nothing() {
    let progress = Progress::default();
    progress.stop();
    let sheets = two_sheets();
    let nets = Arc::new(Nets::build(&sheets));
    assert!(schematic(&sheets, &nets, &look(), &about(), &progress).is_none());
    let program = Program {
        vendor: String::new(),
        name: String::new(),
        version: String::new(),
    };
    let look = BoardLook {
        layers: vec![],
        together: false,
        fit: true,
        frame: true,
        piece: None,
        colours: None,
        options: Options::new("test", program),
        file: String::new(),
    };
    assert!(board(&Board::default(), &look, &about(), &progress).is_none());
}
