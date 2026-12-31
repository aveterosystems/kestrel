//! What a sheet shows of its nets beside their names: supplies and grounds in colours of their own, where labels go on,
//! what the rules ask of pairs, the net under the pointer, and lines under what is wrong.
//! See `pictures.rs` for how to store new pictures.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Nets, Power};
use ecad_render::*;
use gpu::{compare, with_gpu};
use sheets::{label, symbol, wire};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/sheets.rs"]
mod sheets;

const SIZE: [u32; 2] = [1200, 560];

/// A chip with a supply, a ground, a pair and two signals that go on to a part on the sheet `Radio`.
fn schematic() -> Schematic {
    let folder = sheets::Folder::new("signs");
    let all = [
        symbol("Turned", "U1", (60.0, 40.0), 0, ""),
        wire("wire", (67.62, 40.0), (80.0, 40.0)),
        label("global_label", "SDA", "output", (80.0, 40.0), 0),
        wire("wire", (45.0, 40.0), (52.38, 40.0)),
        label("global_label", "SCL", "input", (45.0, 40.0), 180),
        label("label", "SCL", "", (46.0, 40.0), 0),
        wire("wire", (60.0, 46.35), (60.0, 58.0)),
        wire("wire", (60.0, 58.0), (70.0, 58.0)),
        label("label", "VDD", "", (62.0, 58.0), 0),
        wire("wire", (80.0, 50.0), (80.0, 58.0)),
        wire("wire", (80.0, 50.0), (90.0, 50.0)),
        symbol("GND", "#PWR1", (80.0, 58.0), 0, ""),
        wire("wire", (100.0, 30.0), (130.0, 30.0)),
        wire("wire", (100.0, 33.0), (130.0, 33.0)),
        label("label", "D+", "", (101.0, 30.0), 0),
        label("label", "D-", "", (101.0, 33.0), 0),
        "(sheet (at 110 52) (size 20 8) (uuid \"radio\") (property \"Sheetname\" \"Radio\" (at 110 51 0))
          (property \"Sheetfile\" \"b.kicad_sch\" (at 110 62 0)))"
            .into(),
    ];
    let below = [
        symbol("R", "R5", (120.0, 75.0), 0, ""),
        label("global_label", "SDA", "input", (114.92, 75.0), 180),
        label("global_label", "SCL", "input", (125.08, 75.0), 0),
    ];
    let top = folder.0.join("t.kicad_sch");
    std::fs::write(&top, sheets::file("top", &all.concat())).unwrap();
    std::fs::write(folder.0.join("b.kicad_sch"), sheets::file("below", &below.concat())).unwrap();
    ecad_kicad::load_schematic(&top).unwrap().schematic
}

fn style() -> SheetStyle {
    let pair = PairRule {
        nets: ["/D+".into(), "/D-".into()],
        class: "USB".into(),
        width: Some(200_000),
        gap: Some(150_000),
    };
    SheetStyle {
        power: true,
        elsewhere: true,
        pairs: Some(PairRules {
            in_mils: false,
            of: Arc::new(vec![pair]),
        }),
        ..Default::default()
    }
}

fn scene(style: SheetStyle) -> SheetScene {
    let schematic = schematic();
    let nets = Arc::new(Nets::build(&schematic));
    SheetScene::styled(&schematic, 0, &nets, style).unwrap()
}

fn check(name: &str, style: SheetStyle, change: impl FnOnce(&SheetScene, &mut SheetView)) {
    with_gpu(|gpu| {
        let sheet = gpu.upload_sheet(scene(style));
        let mut view = SheetView::new(Camera::fit(sheet.scene.bounds, SIZE, 16.0, false));
        change(&sheet.scene, &mut view);
        compare(&format!("sheet-{name}"), &gpu.draw_sheet(&sheet, &view, SIZE));
    });
}

#[test]
fn power_labels_and_pairs_show_what_they_are() {
    check("signs", style(), |_, _| {});
    check("signs-light", style(), |_, view| {
        view.theme = Arc::new(SheetTheme::light());
    });
}

#[test]
fn supplies_are_told_by_the_pins_they_feed_and_grounds_by_their_names() {
    let scene = scene(style());
    let power = |name: &str| scene.nets.power(&scene.schematic, scene.nets.named(name).unwrap());
    assert_eq!(power("/VDD"), Some(Power::Supply));
    assert_eq!(power("GND"), Some(Power::Ground));
    assert_eq!((power("SDA"), power("/D+")), (None, None));
}

/// A colour that the user gave a net says more than that it brings power.
#[test]
fn a_colour_of_its_own_comes_before_that_of_power() {
    let settings = NetSettings {
        colours: [("/VDD".into(), 0x46c8f0)].into(),
        ..Default::default()
    };
    let own = SheetStyle {
        net_colours: Some(Arc::new(settings)),
        ..style()
    };
    check("signs-own-colour", own, |_, _| {});
}

#[test]
fn the_net_under_the_pointer_and_what_is_wrong() {
    let fault = |item, at: (f64, f64), is_error| SheetFault {
        item,
        at: Point::mm(at.0, at.1),
        is_error,
    };
    check("faults", style(), |scene, view| {
        view.traced = scene.nets.named("/VDD");
        view.hovered = Some(Item::Wire(2));
        view.faults = Arc::new(vec![
            fault(Item::Pin(0, 0), (52.38, 40.0), true),
            fault(Item::Pin(0, 2), (60.0, 33.65), false),
            fault(Item::Label(0), (80.0, 40.0), false),
            fault(Item::Wire(6), (130.0, 30.0), true),
            fault(Item::Symbol(0), (60.0, 40.0), true),
        ]);
        view.flags = Arc::new(Flags {
            shown_by_things: vec![(Point::mm(52.38, 40.0), true)],
            ..Flags::default()
        });
    });
}

/// A sheet that nobody touched is drawn again once a net of it goes on elsewhere.
#[test]
fn a_sheet_follows_where_its_nets_go() {
    let scene = scene(style());
    assert!(scene.with_nets(&scene.schematic, &scene.nets).is_some());
    let mut other = scene.schematic.clone();
    let below = other.instances[1].sheet;
    Arc::make_mut(&mut Arc::make_mut(&mut other.sheets)[below]).symbols = Arc::default();
    let nets = Arc::new(Nets::build(&other));
    assert!(scene.with_nets(&other, &nets).is_none());
}

#[test]
fn readings_may_stand_beside_each_wire_or_label_of_their_net() {
    let readings = [
        ("/VDD", "3.30 V"),
        ("SDA", "1.20 V"),
        ("/D+", "0 V"),
        ("/nowhere", "1 V"),
    ];
    let readings = readings.map(|(net, words)| (Arc::from(net), words.to_owned()));
    let schematic = schematic();
    let nets = Nets::build(&schematic);
    let page = ecad_nets::Page {
        nets: Some(&nets),
        ..ecad_nets::Page::new(&schematic, 0).unwrap()
    };
    let style = SheetStyle {
        readings: Some(Arc::new(readings.into_iter().collect())),
        ..Default::default()
    };
    let signs = NetSigns::of(&style, &page);
    let places: Vec<(&str, &[Item])> = signs
        .readings
        .iter()
        .map(|(words, items)| (words.as_str(), &items[..]))
        .collect();
    // Each net's wires, longest first, then its labels; local nets are named `/VDD`.
    let wanted: [(&str, &[Item]); 3] = [
        ("1.20 V", &[Item::Wire(0), Item::Label(0)]),
        ("3.30 V", &[Item::Wire(2), Item::Wire(3), Item::Label(3)]),
        ("0 V", &[Item::Wire(6), Item::Label(4)]),
    ];
    assert_eq!(places, wanted);
}

/// What is plotted has the colour of its trace, whatever colour its net has, on the sheet it is on and no other.
#[test]
fn what_is_plotted_has_the_colour_of_its_trace() {
    let schematic = schematic();
    let nets = Nets::build(&schematic);
    let settings = NetSettings {
        colours: [("/VDD".into(), 0x46c8f0)].into(),
        ..Default::default()
    };
    let style = SheetStyle {
        net_colours: Some(Arc::new(settings)),
        power: true,
        plotted: Arc::new(Plotted {
            nets: [("/VDD".into(), [255, 0, 0])].into(),
            pins: [((0, Item::Pin(0, 1)), [0, 255, 0]), ((1, Item::Pin(0, 0)), [0, 0, 255])].into(),
        }),
        ..Default::default()
    };
    let colours = |sheet: usize| {
        let page = ecad_nets::Page {
            nets: Some(&nets),
            ..ecad_nets::Page::new(&schematic, sheet).unwrap()
        };
        NetSigns::of(&style, &page).colours
    };
    let rgb = |colour: u32| colour & 0xff_ffff;
    let top = colours(0);
    assert_eq!(top.get(&Item::Wire(2)).copied().map(rgb), Some(0xff_0000));
    assert_eq!(top.get(&Item::Pin(0, 1)).copied().map(rgb), Some(0x00_ff00));
    assert_eq!(top.get(&Item::Pin(0, 0)), None, "that pin is on the other sheet");
    assert_eq!(top.get(&Item::Wire(0)), None);
    assert_eq!(colours(1).get(&Item::Pin(0, 0)).copied().map(rgb), Some(0x00_00ff));
}
