use ecad_model::{CopperUse, Layer, LayerKind, Side, mm, to_mm};
use glam::DVec3;

use super::{standard::standard, *};
use crate::three::parts::place;

pub(super) fn layers() -> Vec<Layer> {
    let layer = |name: &str, kind, side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    vec![
        layer("F.Cu", LayerKind::Copper(CopperUse::Signal), Side::Top),
        layer("B.Cu", LayerKind::Copper(CopperUse::Signal), Side::Bottom),
        layer("F.CrtYd", LayerKind::Courtyard, Side::Top),
        layer("B.CrtYd", LayerKind::Courtyard, Side::Bottom),
        layer("F.Fab", LayerKind::Fab, Side::Top),
        layer("B.Fab", LayerKind::Fab, Side::Bottom),
    ]
}

/// A pad: number, place, size and whether it has a hole.
pub(super) type PadAt<'a> = (&'a str, [f64; 2], [f64; 2], bool);

/// A footprint as KiCad writes it, named `name`, with a model named `model` and a courtyard from corner to corner.
pub(super) fn footprint(name: &str, model: &str, pads: &[PadAt], courtyard: [f64; 4]) -> Footprint {
    let pads: String = pads
        .iter()
        .map(|(n, [x, y], [w, h], hole)| {
            let (kind, drill, layers) = if *hole {
                ("thru_hole circle", format!("(drill {})", w.min(*h) * 0.6), "\"*.Cu\"")
            } else {
                ("smd rect", String::new(), "\"F.Cu\"")
            };
            format!("(pad \"{n}\" {kind} (at {x} {y}) (size {w} {h}) {drill} (layers {layers}))\n")
        })
        .collect();
    let [x0, y0, x1, y1] = courtyard;
    let text = format!(
        "(footprint \"{name}\" (version 20241229) (layer \"F.Cu\")\n{pads}\
         (fp_rect (start {x0} {y0}) (end {x1} {y1}) (stroke (width 0.05) (type solid)) (fill no) (layer \"F.CrtYd\"))\n\
         (model \"{model}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))"
    );
    let read = ecad_kicad::parse_footprint(text.into(), "test.kicad_mod".as_ref(), &layers());
    read.expect("the test's footprint reads").footprint
}

/// The same footprint turned and moved, and on the bottom when `below`, as a board stores it.
pub(super) fn placed(mut footprint: Footprint, angle: f64, below: bool) -> Footprint {
    footprint.place.angle = angle;
    footprint.place.at = ecad_model::Point::mm(12.0, 7.0);
    if below {
        footprint.side = Side::Bottom;
        for pad in &mut footprint.pads {
            pad.at.y = -pad.at.y;
            pad.angle = -pad.angle;
        }
        for shape in &mut footprint.shapes {
            shape.kind.each_point(|p| p.y = -p.y);
            // Each bottom layer follows its top one.
            shape.layer = ecad_model::LayerId(shape.layer.0 + 1);
        }
    }
    for pad in &mut footprint.pads {
        pad.angle += angle;
    }
    footprint
}

fn soic8() -> Footprint {
    let row = |n: usize| {
        let (x, y) = if n <= 4 {
            (-2.475, -1.905 + 1.27 * (n - 1) as f64)
        } else {
            (2.475, 1.905 - 1.27 * (n - 5) as f64)
        };
        (n.to_string(), [x, y])
    };
    let pads: Vec<(String, [f64; 2])> = (1..=8).map(row).collect();
    let pads: Vec<PadAt> = pads
        .iter()
        .map(|(n, at)| (n.as_str(), *at, [1.95, 0.6], false))
        .collect();
    footprint(
        "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm",
        "${KICAD9_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8_3.9x4.9mm_P1.27mm.step",
        &pads,
        [-3.7, -2.7, 3.7, 2.7],
    )
}

#[test]
fn standard_sizes_fill_what_names_leave_out() {
    let chip = standard(Family::ChipResistor, "0603");
    assert_eq!((chip.length, chip.width, chip.height), (Some(1.6), Some(0.8), 0.55));
    let capacitor = standard(Family::ChipCapacitor, "0805");
    assert_eq!((capacitor.length, capacitor.height), (Some(2.0), 1.27));
    let sot = standard(Family::Sot, "SOT-23");
    assert_eq!((sot.leads, sot.width, sot.span), (Some(3), Some(1.3), Some(2.4)));
    assert_eq!(standard(Family::Qfn, "WQFN").height, 0.75);
    assert_eq!(standard(Family::Qfp, "LQFP").height, 1.6);
    assert_eq!(standard(Family::Ssop, "TSSOP").span, Some(6.4));
}

#[test]
fn a_soic_is_sized_from_its_name_and_lands_on_its_pads() {
    let part = soic8();
    let generic = generic(&part, &layers()).unwrap();
    assert_eq!(generic.family, Family::Soic);
    assert_eq!(generic.sizes.leads, 8);
    assert_eq!((generic.sizes.width, generic.sizes.length), (mm(3.9), mm(4.9)));
    // MS-012 says 1.35 to 1.75 mm high.
    assert!((1.35..=1.75).contains(&to_mm(generic.sizes.height)));
    assert_eq!(generic.sizes.span, Some(mm(6.0)));
    assert!(matches!(generic.source, Source::Name(_)));
    assert_eq!(
        generic.fit,
        Fit {
            on_pads: 8,
            leads: 8,
            inside_courtyard: Some(true)
        }
    );
}

#[test]
fn pin_one_is_marked_over_pad_one_whatever_the_turn_and_side() {
    for angle in [0.0, 90.0, 180.0, -90.0, 30.0] {
        for below in [false, true] {
            let part = placed(soic8(), angle, below);
            let generic = generic(&part, &layers()).unwrap();
            assert_eq!(generic.fit.on_pads, 8, "{angle} {below}");
            let mesh = generic.mesh();
            let mark = mesh.pieces.iter().find(|p| p.colour == solid::colour::MARK).unwrap();
            let middle = mark
                .vertices
                .iter()
                .map(|v| DVec3::from(v.at.map(f64::from)))
                .sum::<DVec3>()
                / mark.vertices.len() as f64;
            let model = part.models[0].clone();
            let on_board = place(&part, &model, ecad_model::Point::default(), [0.0, 0.0]).transform_point3(middle);
            let far = |pad: &ecad_model::Pad| {
                let p = part.place.apply(pad.at);
                (to_mm(p.x) - on_board.x).hypot(to_mm(p.y) - on_board.y)
            };
            let nearest = part.pads.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
            assert_eq!(&*nearest.number, "1", "{angle} {below}: the dot is beside pad 1");
            let top = if below { -1.0 } else { 1.0 };
            assert!(on_board.z * top > 1.0, "{angle} {below}: the dot is on top");
        }
    }
}

#[test]
fn every_family_lands_on_its_pads() {
    let two = |pitch: f64, w: f64, h: f64, hole: bool| {
        vec![
            ("1", [-pitch / 2.0, 0.0], [w, h], hole),
            ("2", [pitch / 2.0, 0.0], [w, h], hole),
        ]
    };
    let cases: Vec<(&str, Vec<PadAt>, Family)> = vec![
        (
            "Resistor_SMD:R_0603_1608Metric",
            two(1.65, 0.8, 0.95, false),
            Family::ChipResistor,
        ),
        (
            "Capacitor_SMD:C_0201_0603Metric",
            two(0.64, 0.46, 0.4, false),
            Family::ChipCapacitor,
        ),
        (
            "Resistor_SMD:R_2512_6332Metric",
            two(5.8, 1.5, 3.4, false),
            Family::ChipResistor,
        ),
        (
            "easyeda2kicad:IND-SMD_L4.0-W4.0_XAL4030-332MEC",
            two(2.6, 1.0, 3.4, false),
            Family::PowerInductor,
        ),
        (
            "easyeda2kicad:SOD-123_L2.7-W1.6-LS3.7-FD",
            two(3.3, 0.9, 1.2, false),
            Family::SodDiode,
        ),
        ("Diode_SMD:D_SMB", two(4.3, 2.5, 2.3, false), Family::MouldedDiode),
        (
            "easyeda2kicad:OSC-SMD_L5.0-W3.2",
            two(4.1, 1.9, 2.4, false),
            Family::Crystal,
        ),
        (
            "Capacitor_THT:CP_Radial_D6.3mm_P2.50mm",
            two(2.5, 1.6, 1.6, true),
            Family::Electrolytic,
        ),
        ("LED_THT:LED_D3.0mm", two(2.54, 1.8, 1.8, true), Family::ThroughHoleLed),
    ];
    for (name, pads, family) in cases {
        let part = footprint(name, "missing.step", &pads, [-5.0, -5.0, 5.0, 5.0]);
        let generic = generic(&part, &layers()).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(generic.family, family, "{name}");
        assert_eq!((generic.fit.on_pads, generic.fit.leads), (2, 2), "{name}");
    }
}

#[test]
fn rows_grids_and_connectors_land_on_their_pads() {
    let header: Vec<PadAt> = ["1", "2", "3", "4"]
        .iter()
        .enumerate()
        .map(|(i, n)| (*n, [0.0, 2.54 * i as f64], [1.7, 1.7], true))
        .collect();
    let sot: Vec<PadAt> = [
        ("1", -1.1375, -0.95),
        ("2", -1.1375, 0.0),
        ("3", -1.1375, 0.95),
        ("4", 1.1375, 0.95),
        ("5", 1.1375, 0.0),
        ("6", 1.1375, -0.95),
    ]
    .iter()
    .map(|(n, x, y)| (*n, [*x, *y], [1.325, 0.6], false))
    .collect();
    let names: Vec<String> = (0..81)
        .map(|i| format!("{}{}", ["A", "B", "C", "D", "E", "F", "G", "H", "J"][i / 9], i % 9 + 1))
        .collect();
    let balls: Vec<PadAt> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            (
                n.as_str(),
                [0.8 * (i % 9) as f64 - 3.2, 0.8 * (i / 9) as f64 - 3.2],
                [0.4, 0.4],
                false,
            )
        })
        .collect();
    let qfn: Vec<String> = (1..=28).map(|n| n.to_string()).collect();
    let qfn: Vec<PadAt> = qfn
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let k = (i % 7) as f64 * 0.4 - 1.2;
            let (at, size) = match i / 7 {
                0 => ([-1.95, k], [0.8, 0.2]),
                1 => ([k, 1.95], [0.2, 0.8]),
                2 => ([1.95, -k], [0.8, 0.2]),
                _ => ([-k, -1.95], [0.2, 0.8]),
            };
            (n.as_str(), at, size, false)
        })
        .chain([("29", [0.0, 0.0], [2.6, 2.6], false)])
        .collect();
    let cases: Vec<(&str, Vec<PadAt>, Family, usize)> = vec![
        (
            "Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical",
            header.clone(),
            Family::PinHeader,
            4,
        ),
        ("easyeda2kicad:HDR-TH_4P-P2.54-V-F", header, Family::Socket, 4),
        ("Package_TO_SOT_SMD:SOT-23-6", sot, Family::Sot, 6),
        ("Package_BGA:BGA-81_8.0x8.0mm_Layout9x9_P0.8mm", balls, Family::Bga, 81),
        ("Package_DFN_QFN:QFN-28-1EP_4x4mm_P0.4mm", qfn, Family::Qfn, 28),
    ];
    for (name, pads, family, leads) in cases {
        let part = footprint(name, "missing.step", &pads, [-6.0, -6.0, 6.0, 12.0]);
        let generic = generic(&part, &layers()).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(generic.family, family, "{name}");
        assert_eq!(
            generic.fit,
            Fit {
                on_pads: leads,
                leads,
                inside_courtyard: Some(true)
            },
            "{name}"
        );
    }
}

#[test]
fn a_model_too_big_for_its_courtyard_is_told() {
    let part = footprint(
        "Resistor_SMD:R_2512_6332Metric",
        "x.step",
        &[
            ("1", [-2.9, 0.0], [1.5, 3.4], false),
            ("2", [2.9, 0.0], [1.5, 3.4], false),
        ],
        [-1.0, -1.0, 1.0, 1.0],
    );
    assert_eq!(generic(&part, &layers()).unwrap().fit.inside_courtyard, Some(false));
}

#[test]
fn two_equal_pads_with_no_name_make_a_chip_from_the_pads() {
    let part = footprint(
        "easyeda2kicad:PCB_fuse",
        "x.step",
        &[
            ("1", [-1.0, 0.0], [1.0, 1.2], false),
            ("2", [1.0, 0.0], [1.0, 1.2], false),
        ],
        [-2.0, -1.0, 2.0, 1.0],
    );
    let generic = generic(&part, &layers()).unwrap();
    assert_eq!((generic.family, &generic.source), (Family::ChipResistor, &Source::Pads));
    assert_eq!(generic.sizes.length, mm(2.0));
    let lone = footprint(
        "TestPoint:TestPoint_Pad_D1.5mm",
        "x.step",
        &[("1", [0.0, 0.0], [1.5, 1.5], false)],
        [-1.0, -1.0, 1.0, 1.0],
    );
    assert_eq!(super::generic(&lone, &layers()), None);
}

#[test]
fn metal_and_plastic_are_told_apart_by_their_colours() {
    use crate::three::shape::{Shape, Stuff};
    let generic = generic(&soic8(), &layers()).unwrap();
    let shape = Shape::built(&generic.mesh()).unwrap();
    let made = |colour: ecad_step::Colour| {
        let rgba = colour.map(|c| (c * 255.0).round() as u8);
        shape.corners.iter().find(|c| c.colour == rgba).map(|c| c.stuff)
    };
    assert_eq!(made(solid::colour::TIN), Some(Stuff::Metal as u16));
    assert_eq!(made(solid::colour::BODY), Some(Stuff::Plastic as u16));
    let ceramic = Shape::built(&generic_of("Capacitor_SMD:C_0805_2012Metric").mesh()).unwrap();
    let tan = solid::colour::CERAMIC.map(|c| (c * 255.0).round() as u8);
    assert_eq!(
        ceramic.corners.iter().find(|c| c.colour == tan).map(|c| c.stuff),
        Some(Stuff::Plastic as u16)
    );
}

fn generic_of(name: &str) -> Generic {
    let part = footprint(
        name,
        "x.step",
        &[
            ("1", [-0.95, 0.0], [1.0, 1.45], false),
            ("2", [0.95, 0.0], [1.0, 1.45], false),
        ],
        [-2.0, -1.0, 2.0, 1.0],
    );
    generic(&part, &layers()).unwrap()
}

/// Every part of One-Air-Max, whose model paths are nearly all missing: which got a family and which a box, and how
/// each fits. Run with `--nocapture` to see the list.
#[test]
#[ignore = "needs the corpus"]
fn the_parts_of_one_air_max_get_families() {
    let corpus = std::env::var_os("ECAD_CORPUS").map_or_else(
        || std::path::Path::new(&std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"),
        std::path::PathBuf::from,
    );
    let board = corpus.join("kicad/demos/openair-max/One-Air-Max.kicad_pcb");
    let board = ecad_kicad::load_board(&board).unwrap().board;
    let (mut families, mut boxes, mut off) = (0, vec![], vec![]);
    for part in board.footprints.iter().filter(|f| !f.models.is_empty()) {
        match generic(part, &board.layers) {
            Some(g) => {
                families += 1;
                println!(
                    "{:8} {:16} {:?} {}/{} {:?}  {}",
                    part.reference(),
                    g.family.name(),
                    g.sizes,
                    g.fit.on_pads,
                    g.fit.leads,
                    g.fit.inside_courtyard,
                    part.library
                );
                if g.fit.on_pads < g.fit.leads {
                    off.push(part.reference().to_owned());
                }
            }
            None => boxes.push(format!("{} {}", part.reference(), part.library)),
        }
    }
    println!(
        "{families} with a family, {} with a box: {boxes:#?}\nleads off their pads: {off:?}",
        boxes.len()
    );
    assert!(families >= 184 && boxes.len() <= 11 && off.is_empty());
}
