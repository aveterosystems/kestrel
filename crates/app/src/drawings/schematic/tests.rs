use std::{fs, sync::Arc};

use ecad_model::{Board, Point};
use ecad_nets::{Item, pins};
use ecad_render::{Lettering, SheetStyle, SymbolStyle};
use gpui::{Entity, Modifiers, MouseButton, MouseDownEvent, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    design::Design,
    drawings::DrawingId,
    workspace::{Selection, View, Workspace, tests::open},
};

/// Shows only the schematic, and gives its canvas a size, as there is no graphics card in a test.
fn settle(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        this.view = View::Schematic;
        cx.notify();
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        let rect = this.frame.panes[0];
        this.sliding.drawn.panes[0] = rect;
        this.move_view(DrawingId::Sheet, cx, |e| {
            e.still = true;
            e.next([rect.w as u32, rect.h as u32], 1.);
            e.fit();
        });
    });
}

fn at(view: &Entity<Workspace>, cx: &VisualTestContext, p: Point) -> gpui::Point<gpui::Pixels> {
    view.read_with(cx, |this, cx| {
        let ([x, y], r) = (
            this.eye_of(DrawingId::Sheet, cx).unwrap().on_canvas(p),
            this.sliding.drawn.panes[0],
        );
        point(px(x as f32 + r.x), px(y as f32 + r.y))
    })
}

fn click(view: &Entity<Workspace>, cx: &mut VisualTestContext, p: Point) {
    let p = at(view, cx, p);
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_schematic_and_the_board_select_together(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    // A part selected anywhere opens its sheet.
    view.update(cx, |this, cx| this.select_named(Some("U4".into()), cx));
    settle(&view, cx);
    let (part, middle, pin, gnd) = view.read_with(cx, |this, _| {
        let d = &this.design;
        assert_eq!(d.sheet_name(this.sheet), "Processor");
        let [Item::Symbol(i)] = this.picked_symbols()[..] else {
            panic!("one symbol")
        };
        let y = &this.sheet_scene().unwrap().sheet().symbols[i as usize];
        let part = d.facts.part_of["U4"];
        let pads = &d.board.footprints[part].pads;
        let k = pads.iter().position(|p| d.net_name(p.net) == "GND").unwrap();
        let sheet = this.sheet_scene().unwrap().sheet();
        let pin = pins(sheet, y, 1).nth(k).unwrap();
        // Along the pin, away from the label at its end.
        let way = if pin.angle == 0. { 3 } else { -3 };
        let along = y.apply(pin.at) + Point::new(way * 1_270_000, 0);
        (part, y.place.at, along, pads[k].net)
    });
    view.update(cx, |this, cx| this.select(Selection::Nothing, true, cx));
    click(&view, cx, middle);
    view.read_with(cx, |this, _| assert_eq!(this.selected_parts(), [part]));
    // The pin of a part that is selected already means its net, which lights up on both.
    click(&view, cx, pin);
    view.read_with(cx, |this, cx| {
        assert_eq!(this.selection, Selection::Net(gnd));
        let light = this.sheet_canvas.read(cx).drawer().light.clone().unwrap();
        assert_eq!(this.design.nets.name(light.nets[0]), "GND");
        assert_eq!(this.lit_nets(), [gnd]);
    });
    // Going to another sheet by hand keeps the net lit there.
    view.update(cx, |this, cx| {
        this.set_sheet(1, cx);
        assert!(this.sheet_canvas.read(cx).drawer().light.is_some());
        this.select(Selection::Nothing, true, cx);
        assert!(this.sheet_canvas.read(cx).drawer().light.is_none());
    });
}

#[gpui::test]
fn a_double_click_opens_a_child_sheet_and_a_key_goes_back(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    settle(&view, cx);
    let middle = view.read_with(cx, |this, _| {
        let c = &this.sheet_scene().unwrap().sheet().children[2];
        c.at + Point::new(c.size.0 / 2, c.size.1 / 2)
    });
    click(&view, cx, middle);
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Drawn(vec![(0, Item::Sheet(2))]))
    });
    let e = MouseDownEvent {
        button: MouseButton::Left,
        position: at(&view, cx, middle),
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    };
    cx.simulate_event(e);
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.sheet_name(this.sheet), "USB and debug");
        assert_eq!(this.selection, Selection::Nothing);
    });
    cx.simulate_keystrokes("alt-backspace");
    view.read_with(cx, |this, _| assert_eq!(this.sheet, 0));
}

/// Without a board the parts and nets come from the schematic, and are the same ones.
#[test]
fn a_schematic_alone_has_the_parts_and_nets_of_the_board() {
    let full = crate::example::design();
    let alone = Design::new(Board::default(), full.schematic.clone());
    assert!(!alone.has_board && full.has_board);
    let list = |d: &Design| {
        let pins = |i: &usize| {
            let f = &d.board.footprints[*i];
            let pads = f.pads.iter();
            let pads: Vec<_> = pads
                .map(|p| {
                    (
                        p.number.to_string(),
                        d.net_name(p.net).replace("No net", "Not connected"),
                    )
                })
                .collect();
            (f.reference().to_owned(), f.value().to_owned(), f.library.clone(), pads)
        };
        let nets: Vec<_> = d.facts.net_list.iter().map(|n| d.net_name(*n)).collect();
        (d.facts.part_list.iter().map(pins).collect::<Vec<_>>(), nets)
    };
    let ((parts, nets), (want, want_nets)) = (list(&alone), list(&full));
    assert_eq!(parts.len(), want.len());
    for (a, b) in parts.iter().zip(&want) {
        assert_eq!(a, b);
    }
    assert_eq!(nets, want_nets);
}

fn run(view: &Entity<Workspace>, cx: &mut VisualTestContext, command: &'static str) {
    view.update_in(cx, |this, window, cx| this.run(command, window, cx));
    cx.run_until_parked();
}

fn all_are(this: &Workspace, lettering: Lettering, symbols: SymbolStyle) -> bool {
    this.design.sheet_style
        == SheetStyle {
            lettering,
            symbols,
            variant: None,
            net_colours: Some(Arc::default()),
        }
        && this.design.is_in_style()
}

#[gpui::test]
fn every_sheet_goes_over_at_once_and_nothing_else_changes(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    let place = Point::mm(40., 60.);
    let (schematic, nets, own) = view.read_with(cx, |this, _| {
        let design = &this.design;
        (design.schematic.clone(), design.nets.clone(), design.sheets.clone())
    });
    // Where a place on the sheet is on the canvas, in the next picture.
    let seen = |cx: &mut VisualTestContext, factor: f64| {
        view.update(cx, |this, cx| {
            this.move_view(DrawingId::Sheet, cx, |eye| {
                eye.still = true;
                eye.next([800, 600], 1.);
                if factor != 1. {
                    eye.zoom_at([200., 100.], factor);
                }
                eye.next([800, 600], 1.);
            });
            this.eye_of(DrawingId::Sheet, cx).unwrap().on_canvas(place)
        })
    };
    let whole = seen(cx, 1.);
    let before = seen(cx, 3.);
    assert_ne!(whole, before);
    for (command, letters, style) in [
        ("symbols-us", Lettering::Plex, SymbolStyle::American),
        ("symbols-european", Lettering::Plex, SymbolStyle::European),
        ("symbols-drawn", Lettering::Plex, SymbolStyle::AsDrawn),
        ("symbols-us", Lettering::Plex, SymbolStyle::American),
        ("letters", Lettering::KiCad, SymbolStyle::American),
    ] {
        run(&view, cx, command);
        assert_eq!(seen(cx, 1.), before);
        view.read_with(cx, |this, cx| {
            assert!(all_are(this, letters, style), "{command}");
            let ticked =
                ["symbols-drawn", "symbols-european", "symbols-us", "letters"].map(|name| this.is_ticked(name));
            let symbols = [SymbolStyle::AsDrawn, SymbolStyle::European, SymbolStyle::American].map(|one| one == style);
            assert_eq!(
                ticked,
                [symbols[0], symbols[1], symbols[2], letters == Lettering::KiCad]
            );
            let design = &this.design;
            assert!(Arc::ptr_eq(&design.schematic, &schematic) && Arc::ptr_eq(&design.nets, &nets));
            assert!(!this.has_changes());
            // The canvas is handed the very sheet that clicks are looked up in.
            let shown = this.sheet_canvas.read(cx).drawer().scene();
            assert!(Arc::ptr_eq(shown.unwrap(), this.sheet_scene().unwrap()));
        });
    }
    let changed = view.read_with(cx, |this, _| {
        let pairs = this.design.sheets.iter().flatten().zip(own.iter().flatten());
        pairs.filter(|(new, own)| new.counts() != own.counts()).count()
    });
    assert_eq!(changed, own.len());
    // So does whatever is opened later.
    view.update(cx, |this, cx| this.set_design(crate::example::design(), None, cx));
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(all_are(this, Lettering::KiCad, SymbolStyle::American))
    });
}

const SHEET: &str = r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "top") (paper "A4") (lib_symbols
    (symbol "own:R" (property "Reference" "R" (at 0 0 0))
        (symbol "R_0_1" (rectangle (start -1.016 -2.54) (end 1.016 2.54) (stroke (width 0.254) (type default))
            (fill (type none))))
        (symbol "R_1_1" (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
            (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2")))))
    (symbol (lib_id "own:R") (at 50.8 50.8 0) (unit 1) (on_board yes) (in_bom yes) (uuid "r")
        (property "Reference" "R1" (at 50.8 50.8 0)) (property "Value" "1k" (at 50.8 50.8 0))
        (instances (project "t" (path "/top" (reference "R1") (unit 1))))))"#;

#[gpui::test]
fn what_is_saved_is_the_same_in_every_style(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("ecad-symbols-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (sheet, board) = (folder.join("t.kicad_sch"), folder.join("t.kicad_pcb"));
    let small = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/small.kicad_pcb");
    fs::write(&sheet, SHEET).unwrap();
    fs::write(folder.join("t.kicad_pro"), "{}").unwrap();
    let (view, cx) = open(crate::example::design(), cx);
    let saved = ["symbols-drawn", "symbols-us"].map(|command| {
        fs::copy(&small, &board).unwrap();
        run(&view, cx, command);
        view.update_in(cx, |this, window, cx| this.open_file(board.clone(), window, cx));
        cx.run_until_parked();
        let lines = view.update(cx, |this, cx| {
            assert_eq!(this.file.as_ref(), Some(&board));
            assert!(this.design.sheet_style.symbols == this.settings.symbol_style && this.design.is_in_style());
            this.select(Selection::Parts(vec![0]), false, cx);
            this.design.sheets[0].as_ref().unwrap().counts()
        });
        run(&view, cx, "rotate");
        run(&view, cx, "save");
        view.read_with(cx, |this, _| assert!(!this.has_changes()));
        (lines, fs::read_to_string(&board).unwrap())
    });
    let kept = fs::read_to_string(&sheet).unwrap();
    let before = fs::read_to_string(small).unwrap();
    fs::remove_dir_all(folder).unwrap();
    assert_ne!(saved[0].0, saved[1].0, "the resistor is drawn another way");
    assert!(saved[0].1 == saved[1].1 && saved[0].1 != before, "the board");
    assert_eq!(kept, SHEET);
}

#[gpui::test]
fn an_edit_and_its_undo_keep_the_style(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    run(&view, cx, "vsch");
    run(&view, cx, "all");
    // The switch comes while the nets are still being worked out for the edit, and once more after that.
    view.update_in(cx, |this, window, cx| {
        this.run("rotate", window, cx);
        assert!(this.drafting.is_behind());
        this.run("letters", window, cx);
        this.run("symbols-european", window, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(all_are(this, Lettering::KiCad, SymbolStyle::European) && this.drafting.is_unsaved())
    });
    view.update_in(cx, |this, window, cx| {
        this.run("letters", window, cx);
        this.run("undo", window, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(all_are(this, Lettering::Plex, SymbolStyle::European) && !this.drafting.is_unsaved())
    });
}
