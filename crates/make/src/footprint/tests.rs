//! Exact cases, worked out by hand or taken from a datasheet.

use ecad_model::{PadKind, Point, ShapeKind, mm, to_mm};
use ecad_parts::plain_layers;
use serde_json::json;

use super::*;

fn package(what: serde_json::Value) -> Package {
    serde_json::from_value(what).unwrap()
}

fn made(what: serde_json::Value) -> Made {
    make(&package(what), &Limits::default()).unwrap()
}

/// Number, x, y, width and height of each copper pad, in millimetres.
fn pads(made: &Made) -> Vec<(String, [f64; 4])> {
    let copper = made.read.footprint.pads.iter().filter(|pad| !pad.number.is_empty());
    copper
        .map(|pad| {
            let figures = [pad.at.x, pad.at.y, pad.size.0, pad.size.1].map(to_mm);
            (pad.number.to_string(), figures)
        })
        .collect()
}

fn soic() -> serde_json::Value {
    // JEDEC MS-012 variation AA, as KiCad's generator has it.
    json!({
        "style": "gull_wing", "body": ["3.9", "4.9"], "sides": [4, 0, 4, 0], "pitch": 1.27,
        "span": ["5.8-6.2", "5.8-6.2"], "lead_length": "0.4-1.27", "lead_width": "0.31-0.51",
    })
}

#[test]
fn a_size_is_read_in_every_way_that_datasheets_write_it() {
    let size = |text: &str| {
        let size: Size = text.parse().unwrap();
        [size.least, size.usual, size.most].map(to_mm)
    };
    assert_eq!(size("0.4"), [0.4; 3]);
    assert_eq!(size("0.35 - 0.45 mm"), [0.35, 0.4, 0.45]);
    assert_eq!(size("0.35..0.45"), [0.35, 0.4, 0.45]);
    assert_eq!(size("0.3/0.45/0.5"), [0.3, 0.45, 0.5]);
    assert_eq!(size("0,4 ± 0,05"), [0.35, 0.4, 0.45]);
    assert_eq!(size("0.4+/-0.05"), [0.35, 0.4, 0.45]);
    assert_eq!(size("0.4+0.1-0.05"), [0.35, 0.4, 0.5]);
    for wrong in ["", "x", "0.5-0.4", "1-2-3-4", "-3", "1e9", "nan"] {
        assert!(wrong.parse::<Size>().is_err(), "{wrong}");
    }
    for text in ["0.4", "0.35-0.45", "0.3/0.45/0.5"] {
        assert_eq!(text.parse::<Size>().unwrap().to_string(), text);
    }
}

#[test]
fn an_soic_has_the_pads_of_the_standard() {
    let made = made(soic());
    // Zmax = 5.8 + 2·0.35 + √(0.4² + 0.1² + 0.05²) = 6.915 → 6.9. The gap between the leads is 3.26 to 5.4 with a
    // likely tolerance of √(0.4² + 2·0.87²) = 1.294, so at most 4.977, and Gmin = 4.977 − 0.7 − 1.299 = 2.978 → 3.0.
    // Xmax = 0.31 + 0.06 + √(0.2² + 0.1² + 0.05²) = 0.599 → 0.6.
    let pads = pads(&made);
    assert_eq!(pads[0], ("1".into(), [-2.475, -1.905, 1.95, 0.6]));
    assert_eq!(pads[3], ("4".into(), [-2.475, 1.905, 1.95, 0.6]));
    assert_eq!(pads[4], ("5".into(), [2.475, 1.905, 1.95, 0.6]));
    assert_eq!(pads[7], ("8".into(), [2.475, -1.905, 1.95, 0.6]));
    assert_eq!(made.name, "SOIC-8_3.9x4.9mm_P1.27mm");
    assert_eq!(
        made.notes,
        ["IPC-7351B table 3-2, level B: toe 0.35, heel 0.35, side 0.03 mm."]
    );
}

#[test]
fn every_kind_passes_the_checks_of_the_footprint_editor() {
    let layers = plain_layers();
    for package in every_kind() {
        let made = made(package);
        let found = ecad_check::footprint::check(&made.read.footprint, &layers);
        assert!(found.is_empty(), "{}: {found:?}", made.name);
        assert!(
            made.text.contains("(descr ") && made.text.contains("(tags "),
            "{}",
            made.text
        );
    }
}

fn every_kind() -> Vec<serde_json::Value> {
    vec![
        soic(),
        json!({ "style": "chip", "body": ["1.5-1.7", "0.7-0.95"], "lead_length": "0.15-0.4" }),
        json!({ "style": "chip", "body": ["1.0", "0.5"], "lead_length": "0.1-0.3" }),
        json!({ "style": "melf", "body": ["3.3-3.7", "1.35-1.6"], "lead_length": "0.2-0.5", "polarised": true }),
        json!({ "style": "folded", "body": ["3.2±0.2", "1.6±0.2"], "lead_length": "0.8±0.3", "lead_width": "1.2±0.1",
            "polarised": true }),
        json!({ "style": "gull_wing", "body": [1.6, 2.9], "sides": [3, 0, 3, 0], "missing": ["5"], "pitch": 0.95,
            "span": [2.8, 2.8], "lead_length": "0.3-0.6", "lead_width": "0.3-0.5" }),
        json!({ "style": "gull_wing", "body": [7, 7], "sides": [12, 12, 12, 12], "pitch": 0.5, "span": ["9±0.2", "9±0.2"],
            "lead_length": "0.45-0.75", "lead_width": "0.17-0.27" }),
        json!({ "style": "flat_lead", "body": [1.2, 1.6], "sides": [3, 0, 3, 0], "pitch": 0.5, "span": [1.6, 1.6],
            "lead_length": "0.1-0.3", "lead_width": "0.17-0.27" }),
        json!({ "style": "no_lead", "body": [3, 3], "sides": [4, 4, 4, 4], "pitch": 0.5, "lead_length": "0.3-0.5",
            "lead_width": "0.18-0.3", "exposed": { "size": [1.7, 1.7], "vias": [2, 2] } }),
        json!({ "style": "balls", "body": [6, 6], "columns": 8, "rows": 8, "pitch": 0.65, "lead_width": 0.35 }),
        json!({ "style": "lands", "body": [4, 4], "columns": 4, "rows": 4, "pitch": 0.8, "lead_width": 0.4 }),
        json!({ "style": "holes", "columns": 2, "rows": 5, "pitch": 2.54, "lead_width": 0.9 }),
        json!({ "style": "holes", "columns": 2, "rows": 4, "pitch": 2.54, "column_pitch": 7.62, "lead_width": 0.6,
            "around": true, "body": [6.4, 9.8] }),
        bmp390(),
    ]
}

/// BMP390 datasheet BST-BMP390-DS002-07, page 49: the outline from below, which Bosch says to take as land pattern.
fn bmp390() -> serde_json::Value {
    let pad = |number: &str, x: f64, y: f64, w: f64, h: f64| json!({ "number": number, "at": [x, y], "size": [w, h] });
    let mut pads = vec![
        pad("1", -0.25, -0.7625, 0.25, 0.275),
        pad("2", 0.25, -0.7625, 0.25, 0.275),
        pad("6", 0.25, 0.7625, 0.25, 0.275),
        pad("7", -0.25, 0.7625, 0.25, 0.275),
    ];
    for (n, y) in [-0.5, 0., 0.5].into_iter().enumerate() {
        pads.push(pad(&(3 + n).to_string(), 0.7625, y, 0.275, 0.25));
        pads.push(pad(&(10 - n).to_string(), -0.7625, y, 0.275, 0.25));
    }
    json!({ "style": "drawn", "name": "Bosch_LGA-10_2x2mm", "body": [2, 2], "from_below": true, "pads": pads })
}

#[test]
fn a_drawing_from_below_is_turned_over() {
    let made = made(bmp390());
    let pads = pads(&made);
    let at = |number: &str| pads.iter().find(|pad| pad.0 == number).unwrap().1;
    // Page 46 shows it from above: 1 at the top right, 3 to 5 down the left side.
    assert_eq!(at("1"), [0.25, -0.7625, 0.25, 0.275]);
    assert_eq!(at("3"), [-0.7625, -0.5, 0.275, 0.25]);
    assert_eq!(at("10"), [0.7625, -0.5, 0.275, 0.25]);
}

#[test]
fn an_exposed_pad_has_paste_in_parts_and_vias_the_board_allows() {
    let qfn = json!({ "style": "no_lead", "body": [4, 4], "sides": [6, 6, 6, 6], "pitch": 0.5, "lead_length": "0.3-0.5",
        "lead_width": "0.18-0.3", "exposed": { "size": [2.6, 2.6], "vias": [3, 3], "hole": 0.2 } });
    let made = made(qfn.clone());
    let all = &made.read.footprint.pads;
    let area = |pad: &ecad_model::Pad| to_mm(pad.size.0) * to_mm(pad.size.1);
    let paste: Vec<_> = all.iter().filter(|pad| pad.number.is_empty()).collect();
    assert_eq!(paste.len(), 4);
    let share = paste.iter().map(|pad| area(pad)).sum::<f64>() / (2.6 * 2.6);
    assert!((share - 0.65).abs() < 0.001, "{share}");
    let vias: Vec<_> = all.iter().filter(|pad| pad.kind == PadKind::Through).collect();
    assert_eq!(vias.len(), 9);
    assert!(
        vias.iter()
            .all(|via| &*via.number == "25" && via.drill == Some((300_000, 300_000)))
    );
    assert!(
        made.notes
            .iter()
            .any(|note| note.contains("0.3 mm, as the board can't have 0.2 mm"))
    );
    assert!(made.name.ends_with("_ThermalVias"));

    // A board that allows the smaller hole gets it, and none are there unless asked for.
    let fine = Limits {
        hole: mm(0.2),
        ..Limits::default()
    };
    let small = make(&package(qfn.clone()), &fine).unwrap();
    assert!(
        small
            .read
            .footprint
            .pads
            .iter()
            .any(|pad| pad.drill == Some((200_000, 200_000)))
    );
    let mut plain = package(qfn);
    plain.exposed.as_mut().unwrap().vias = [0, 0];
    let plain = make(&plain, &Limits::default()).unwrap();
    assert!(plain.read.footprint.pads.iter().all(|pad| pad.drill.is_none()));
}

#[test]
fn leads_keep_off_a_large_exposed_pad() {
    let qfn = |ep: f64| {
        json!({ "style": "no_lead", "body": [3, 3], "sides": [4, 4, 4, 4], "pitch": 0.5, "lead_length": "0.3-0.5",
            "lead_width": "0.18-0.3", "exposed": { "size": [ep, ep] } })
    };
    let inner = |made: &Made| {
        let [x, _, w, _] = pads(made)[0].1;
        -x - w / 2.
    };
    let (small, large) = (made(qfn(1.4)), made(qfn(1.9)));
    assert!(
        large
            .notes
            .iter()
            .filter(|note| note.contains("shorter at the heel"))
            .count()
            == 1,
        "{:?}",
        large.notes
    );
    assert!(inner(&small) < 1.15);
    assert!((inner(&large) - 1.15).abs() < 1e-6, "{}", inner(&large));
}

#[test]
fn pads_at_the_corners_keep_apart() {
    let made = made(
        json!({ "style": "no_lead", "body": [3, 3], "sides": [5, 5, 5, 5], "pitch": 0.4,
        "lead_length": "0.4-0.6", "lead_width": "0.15-0.25" }),
    );
    assert!(
        made.notes
            .iter()
            .any(|note| note.contains("between those at the corners")),
        "{:?}",
        made.notes
    );
    let pads = pads(&made);
    let [first, last] = [pads[0].1, pads[19].1];
    // The corner of pad 1 that is nearest to pad 20, both with corners of 0.05 mm.
    let across = (last[0] - last[2] / 2.) - (first[0] + first[2] / 2.);
    let along = (first[1] - first[3] / 2.) - (last[1] + last[3] / 2.);
    let apart = (across + 0.1).hypot(along + 0.1) - 0.1;
    assert!((0.2..0.215).contains(&apart), "{apart}");
}

#[test]
fn places_are_counted_round_the_body() {
    let numbers = |more: serde_json::Value| {
        let mut what = json!({ "style": "no_lead", "body": [2, 2], "sides": [2, 1, 2, 1], "pitch": 0.5,
            "lead_length": 0.3, "lead_width": 0.2 });
        what.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let made = made(what);
        // Pads by where they are: left from the top, bottom, right from the bottom, top.
        let find = |x: i64, y: i64| {
            let is_there = |pad: &&ecad_model::Pad| (pad.at.x.signum(), pad.at.y.signum()) == (x, y);
            made.read
                .footprint
                .pads
                .iter()
                .find(is_there)
                .map_or("-", |pad| &*pad.number)
                .to_owned()
        };
        [(-1, -1), (-1, 1), (0, 1), (1, 1), (1, -1), (0, -1)]
            .map(|(x, y)| find(x, y))
            .join("")
    };
    assert_eq!(numbers(json!({})), "123456");
    assert_eq!(numbers(json!({ "clockwise": true })), "165432");
    assert_eq!(numbers(json!({ "first": 6 })), "234561");
    assert_eq!(numbers(json!({ "missing": ["3"] })), "12-345");
}

#[test]
fn pins_through_the_board_have_room_and_pad_1_at_the_origin() {
    let header = made(json!({ "style": "holes", "columns": 2, "rows": 3, "pitch": 2.54, "lead_width": 0.9 }));
    let all = &header.read.footprint.pads;
    // 0.9 + 0.2 by IPC-2222, and 1.1 + 0.1 + 0.5 by IPC-2221.
    assert_eq!(
        (all[0].drill, all[0].size),
        (Some((mm(1.1), mm(1.1))), (mm(1.7), mm(1.7)))
    );
    assert_eq!((all[0].at.x, all[0].at.y), (0, 0));
    assert_eq!((all[1].at.x, all[1].at.y), (mm(2.54), 0));
    assert_eq!((all[2].at.x, all[2].at.y), (0, mm(2.54)));
    assert_eq!(header.name, "PinHeader_2x03_P2.54mm_Vertical");
    assert!(header.read.footprint.flags.through_hole && !header.read.footprint.flags.smd);

    let fine = made(json!({ "style": "holes", "columns": 1, "rows": 9, "pitch": 1.27, "lead_width": 0.45 }));
    assert_eq!(fine.read.footprint.pads[0].size, (mm(1.25), mm(1.05)));
    assert!(fine.notes.iter().any(|note| note.contains("close together")));
    let error = make(
        &package(json!({ "style": "holes", "columns": 1, "rows": 9, "pitch": 1.0, "lead_width": 0.8 })),
        &Limits::default(),
    );
    assert!(error.unwrap_err().contains("copper round it"));

    let dip = made(
        json!({ "style": "holes", "columns": 2, "rows": 4, "pitch": 2.54, "column_pitch": 7.62,
        "lead_width": 0.6, "around": true }),
    );
    let last = &dip.read.footprint.pads[7];
    assert_eq!((&*last.number, last.at.x, last.at.y), ("8", mm(7.62), 0));
    assert_eq!(dip.name, "DIP-8_W7.62mm");
}

#[test]
fn balls_are_named_without_letters_that_look_like_others() {
    let names: Vec<String> = [7, 8, 13, 14, 19, 20, 21].map(pads::row_letters).to_vec();
    assert_eq!(names, ["H", "J", "P", "R", "Y", "AA", "AB"]);
}

#[test]
fn what_is_missing_or_cannot_be_is_said() {
    let error = |what: serde_json::Value| make(&package(what), &Limits::default()).unwrap_err();
    assert_eq!(error(json!({ "style": "gull_wing" })), "The pitch is missing.");
    assert_eq!(error(json!({ "style": "chip" })), "The size of the body is missing.");
    assert_eq!(
        error(json!({ "style": "drawn", "body": [1, 1] })),
        "The package has no pins."
    );
    let mut long = soic();
    long["lead_length"] = json!("3.5");
    assert!(error(long).contains("meet in the middle"));
    let mut many = soic();
    many["sides"] = json!([4_000_000, 0, 1, 0]);
    assert!(error(many).contains("at most 100"));
    assert!(serde_json::from_value::<Package>(json!({ "pich": 1 })).is_err());
}

#[test]
fn silkscreen_and_courtyard_are_as_the_convention_has_them() {
    let layers = plain_layers();
    for package in every_kind() {
        let made = made(package);
        let on = |name: &str| {
            let on = super::layer(&layers, name);
            let shapes = made.read.footprint.shapes.iter().filter(move |shape| shape.layer == on);
            shapes.cloned().collect::<Vec<_>>()
        };
        assert!(
            on("F.SilkS").iter().all(|shape| shape.width == 120_000),
            "{}",
            made.name
        );
        assert_eq!(on("F.Fab").len(), 1);
        let courtyard = on("F.CrtYd");
        assert_eq!(courtyard[0].width, 50_000);
        let ShapeKind::Rect { a, b, .. } = courtyard[0].kind else {
            panic!("no courtyard")
        };
        let on_grid = [a.x, a.y, b.x, b.y].iter().all(|edge| edge % 10_000 == 0);
        assert!(on_grid, "{}: {a:?} {b:?}", made.name);
    }
}

#[test]
fn pads_come_from_a_table_with_titles_or_without() {
    let plain = pads_from_table("1 -0.76 -0.5 0.275 0.25\n2 -0.76 0 0.275 0.25").unwrap();
    assert_eq!((plain[1].at, plain[1].size), ([-0.76, 0.], [0.275, 0.25]));
    let titled = "Shape\tX (mm)\tY (mm)\tPad\tW\tL\tDrill\nround\t1\t−2\tA1\t1.6\t1.6\t0.8\nsquare\t0\t0\t\t1\t2\t";
    let titled = pads_from_table(titled).unwrap();
    assert_eq!(
        (&*titled[0].number, titled[0].at, titled[0].hole),
        ("A1", [1., -2.], [0.8; 2])
    );
    assert_eq!((titled[1].shape, titled[1].size), (DrawnShape::Square, [1., 2.]));
    for (table, why) in [
        ("", "empty"),
        ("1 0 0 1", "height"),
        ("1 0 0 1 1 star", "star"),
        ("1 0 up 1 1", "no y"),
        ("1 0 inf 1 1", "no y"),
        ("1, 0, 0, 1, 2, oval, 0.6, 1.7", "more than 7 figures. A slot"),
        ("1, 0, 0, 1, 2, oval, 0.6x", "slot “0.6x”"),
        ("1, 0, 0, 1, 2, oval, 0.6x1x1", "slot"),
    ] {
        let said = pads_from_table(table).unwrap_err();
        assert!(said.contains(why), "{table}: {said}");
    }
}

/// The shell and the locating pegs of a USB-C socket: GCT USB4105, drawing revision B, page 1.
#[test]
fn a_land_pattern_has_slots_and_holes_without_copper() {
    let pads =
        pads_from_table("S1, -4.32, -2.09, 1.0, 2.1, oval, 0.6x1.7\n, -2.89, -1.59, 0.65, 0.65, round, 0.65").unwrap();
    let made =
        made(json!({ "style": "drawn", "name": "USB4105", "body": [8.94, 7.35], "from_below": true, "pads": pads }));
    let [shell, peg] = &made.read.footprint.pads[..] else {
        panic!("{:?}", made.read.footprint.pads)
    };
    assert_eq!((shell.kind, shell.drill), (PadKind::Through, Some((mm(0.6), mm(1.7)))));
    assert_eq!(
        (peg.kind, peg.drill, peg.size),
        (PadKind::Unplated, Some((mm(0.65), mm(0.65))), (mm(0.65), mm(0.65)))
    );
    assert_eq!(peg.at, Point::mm(2.89, -1.59));
    let error = |table: &str| {
        let pads = pads_from_table(table).unwrap();
        let drawn = json!({ "style": "drawn", "body": [2, 2], "pads": pads });
        make(&package(drawn), &Limits::default()).unwrap_err()
    };
    assert!(error("1, 0, 0, 1, 1, oval, 0.6x1.7").contains("larger than the pad"));
}

#[test]
fn a_connector_shows_the_edge_of_the_board_and_prints_nothing_past_it() {
    let drawn = |edge: [f64; 2]| {
        let pads = pads_from_table("1, 0, -3, 1, 1").unwrap();
        json!({ "style": "drawn", "name": "J", "body": [10, 8], "pads": pads, "board_edge": edge })
    };
    let made_so = made(drawn([0., 3.5]));
    let part = &made_so.read.footprint;
    assert!(
        part.texts
            .iter()
            .any(|text| &*text.text == "PCB Edge" && text.at.y < mm(3.5))
    );
    let layers = plain_layers();
    let lines_on = |name: &str| {
        let on = part
            .shapes
            .iter()
            .filter(|shape| &*layers[shape.layer.0 as usize].name == name);
        on.filter_map(|shape| match shape.kind {
            ShapeKind::Line { start, end } => Some([start, end]),
            _ => None,
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(lines_on("Dwgs.User"), [[Point::mm(-5., 3.5), Point::mm(5., 3.5)]]);
    let silk = lines_on("F.SilkS");
    assert!(
        !silk.is_empty() && silk.iter().flatten().all(|at| at.y < mm(3.4)),
        "{silk:?}"
    );
    // A body that stops far from the edge was not measured from its middle.
    assert!(
        made(drawn([0., 7.]))
            .notes
            .iter()
            .any(|note| note.contains("3.00 mm before the edge"))
    );
    assert!(
        make(&package(drawn([2., 3.])), &Limits::default())
            .unwrap_err()
            .contains("straight out")
    );
}
