//! Parts laid out from the outline their footprint draws, against the outlines and heights of their datasheets.

use ecad_model::{mm, to_mm};

use super::{
    tests::{footprint, layers, placed},
    *,
};

/// A footprint named `name` with its body drawn on the fabrication layer, a courtyard 0.25 mm around that, and pins.
pub(super) fn drawn(
    name: &str,
    description: &str,
    body: &str,
    corners: [f64; 4],
    pads: &[(&str, [f64; 2])],
) -> Footprint {
    let pads: Vec<_> = pads.iter().map(|(n, at)| (*n, *at, [2.0, 2.0], true)).collect();
    let [x0, y0, x1, y1] = corners;
    let around = [x0 - 0.25, y0 - 0.25, x1 + 0.25, y1 + 0.25];
    let mut part = footprint(name, "${KICAD9_3DMODEL_DIR}/missing.step", &pads, around);
    part.description = Some(description.into());
    let text = format!("(footprint \"body\" (version 20241229) (layer \"F.Cu\") {body})");
    let read = ecad_kicad::parse_footprint(text.into(), "body.kicad_mod".as_ref(), &layers());
    part.shapes.extend(read.unwrap().footprint.shapes);
    part
}

pub(super) fn rectangle([x0, y0, x1, y1]: [f64; 4]) -> String {
    format!("(fp_rect (start {x0} {y0}) (end {x1} {y1}) (stroke (width 0.1) (type solid)) (fill no) (layer \"F.Fab\"))")
}

/// Omron's G2RL-1 as KiCad draws it.
fn g2rl() -> Footprint {
    let corners = [-2.5, -2.3, 10.0, 26.5];
    let pads = [
        ("11", [7.5, 20.0]),
        ("12", [0.0, 16.5]),
        ("14", [0.0, 23.5]),
        ("A1", [0.0, 0.0]),
        ("A2", [7.5, 0.0]),
    ];
    let name = "Relay_THT:Relay_SPDT_Omron_G2RL-1";
    drawn(name, "Omron Relay, SPDT", &rectangle(corners), corners, &pads)
}

/// The top and the bottom of a model, and its box seen from above.
fn reach(generic: &Generic) -> ([f64; 2], [[f64; 2]; 2]) {
    let heights = generic
        .mesh()
        .pieces
        .into_iter()
        .flat_map(|p| p.vertices)
        .map(|v| f64::from(v.at[2]));
    let z = heights.fold([f64::MAX, f64::MIN], |[low, high], z| [low.min(z), high.max(z)]);
    (z, generic.reach(&generic.solid()))
}

#[test]
fn a_relay_has_its_outline_and_the_height_of_its_datasheet() {
    for (angle, below) in [(0.0, false), (90.0, false), (30.0, true)] {
        let generic = generic(&placed(g2rl(), angle, below), &layers()).unwrap();
        assert_eq!(generic.family, Family::Relay);
        // Omron's sheet: 28.8 x 12.5 mm and 15.7 mm high at most.
        assert_eq!((generic.sizes.length, generic.sizes.width), (mm(28.8), mm(12.5)));
        assert_eq!(generic.sizes.height, mm(15.7));
        assert_eq!(generic.source, Source::Outline(Height::Datasheet("Omron G2RL")));
        let fit = Fit {
            on_pads: 5,
            leads: 5,
            inside_courtyard: Some(true),
        };
        assert_eq!(generic.fit, fit, "{angle} {below}");
        let ([low, high], _) = reach(&generic);
        assert!((high - 15.7).abs() < 0.01 && low < -1.6, "{low} to {high}");
    }
}

#[test]
fn a_part_with_no_size_anywhere_stays_a_block() {
    let part = drawn(
        "Relay_THT:Relay_SPDT_Omron_G2RL-1",
        "",
        "",
        [0.0, 0.0, 8.0, 20.0],
        &[("1", [1.0, 1.0])],
    );
    assert_eq!(generic(&part, &layers()), None);
    // A socket says nothing of the relay in it, and an electronic fuse is a chip.
    for name in [
        "Relay_THT:Relay_Socket_DPDT_Finder_96.12",
        "Fuse:Fuse_Bourns_TBU-CA",
        "Sensor:Sensor_X",
    ] {
        let corners = [0.0, 0.0, 8.0, 20.0];
        let part = drawn(name, "", &rectangle(corners), corners, &[("1", [1.0, 1.0])]);
        assert_eq!(generic(&part, &layers()), None, "{name}");
    }
}

#[test]
fn sizes_in_a_name_stand_in_for_an_outline() {
    let pads = [("1", [0.0, 0.0]), ("2", [7.6, 0.0])];
    let name = "easyeda2kicad:BUZ-TH_BD12.0-P7.60-H9.5-FD";
    let generic = generic(&drawn(name, "", "", [-2.2, -6.0, 9.8, 6.0], &pads), &layers()).unwrap();
    assert_eq!(
        (generic.family, generic.source),
        (Family::Buzzer, Source::Name(name.into()))
    );
    assert_eq!((generic.sizes.length, generic.sizes.height), (mm(12.0), mm(9.5)));
    assert_eq!(generic.fit.inside_courtyard, Some(true));
}

/// Name, description, half the body along x and y, half the way between the pads, family and height.
type Expected<'a> = (&'a str, &'a str, [f64; 2], f64, Family, f64, Height);

#[test]
fn heights_come_from_the_text_then_the_datasheet_then_the_usual() {
    use Height::{Datasheet, Usual, Written};
    let cases: [Expected; 14] = [
        (
            "Relay_THT:Relay_DPDT_Finder_40.62",
            "body size 29x12.4mm, height 25mm",
            [14.5, 6.2],
            12.5,
            Family::Relay,
            25.0,
            Written,
        ),
        (
            "Transformer_THT:Transformer_Myrra_EI30-5_44000",
            "encapsulated, 32.6 x 27.6 x 15.3mm, https",
            [16.3, 13.8],
            10.0,
            Family::Transformer,
            15.3,
            Written,
        ),
        (
            "Buzzer_Beeper:MagneticBuzzer_PUI_SMT-1028",
            "10x10x3,5mm",
            [5.0, 5.0],
            4.0,
            Family::Buzzer,
            3.5,
            Written,
        ),
        (
            "Buzzer_Beeper:Buzzer_D14mm_H7mm_P10mm",
            "",
            [7.0, 7.0],
            5.0,
            Family::Buzzer,
            7.0,
            Written,
        ),
        (
            "Converter_DCDC:Converter_DCDC_TRACO_TEN10-110xxWIRH_THT",
            "",
            [15.9, 10.2],
            7.6,
            Family::PowerModule,
            10.5,
            Datasheet("Traco TEN 10WIRH"),
        ),
        (
            "Converter_DCDC:Converter_DCDC_TRACO_TSR1.5-24xxE",
            "",
            [5.0, 3.2],
            2.54,
            Family::PowerModule,
            14.87,
            Datasheet("Traco TSR 1.5E"),
        ),
        (
            "Transformer_THT:Transformer_Myrra_EF20_7408x",
            "flyback",
            [10.5, 10.5],
            7.6,
            Family::OpenTransformer,
            22.0,
            Datasheet("Myrra 74080"),
        ),
        (
            "Fuse:Fuse_Bourns_MF-RG1000",
            "PTC Resettable Fuse",
            [8.2, 1.5],
            2.5,
            Family::ResettableFuse,
            25.2,
            Datasheet("Bourns MF-RG"),
        ),
        (
            "TerminalBlock_RND:TerminalBlock_RND_205-00069_1x04",
            "",
            [15.0, 5.2],
            11.25,
            Family::TerminalBlock,
            14.3,
            Datasheet("RND 205"),
        ),
        (
            "TerminalBlock_4Ucon:TerminalBlock_4Ucon_1x02_P3.50mm_Vertical",
            "",
            [3.9, 4.2],
            1.75,
            Family::TerminalBlock,
            7.0,
            Datasheet("4Ucon 10693"),
        ),
        (
            "Relay_THT:Relay_SPST_Somebody_ZZ1",
            "",
            [14.0, 6.0],
            10.0,
            Family::Relay,
            15.7,
            Usual,
        ),
        // A holder's size of fuse and a series that starts with H are not heights.
        (
            "Fuse:Fuseholder_Cylinder-5x20mm_EATON_H15-V-1_Vertical_Closed",
            "",
            [5.9, 6.0],
            5.0,
            Family::FuseHolder,
            32.6,
            Usual,
        ),
        (
            "Fuse:Fuseholder_Clip-5x20mm_Littelfuse_111_Inline",
            "Cylinder Fuse",
            [10.5, 2.65],
            10.0,
            Family::FuseClips,
            7.3,
            Usual,
        ),
        (
            "Transformer_THT:Transformer_Toroid_Horizontal_D10.0mm",
            "",
            [5.0, 5.0],
            7.0,
            Family::Toroid,
            4.5,
            Usual,
        ),
    ];
    for (name, description, [x, y], pad, family, height, from) in cases {
        let corners = [-x, -y, x, y];
        let part = drawn(
            name,
            description,
            &rectangle(corners),
            corners,
            &[("1", [-pad, 0.0]), ("2", [pad, 0.0])],
        );
        let generic = generic(&part, &layers()).unwrap();
        assert_eq!(
            (generic.family, &generic.source),
            (family, &Source::Outline(from)),
            "{name}"
        );
        assert!(
            (to_mm(generic.sizes.height) - height).abs() < 1e-3,
            "{name} {}",
            to_mm(generic.sizes.height)
        );
        assert_eq!(generic.fit.on_pads, 2, "{name}");
        let ([_, top], [min, max]) = reach(&generic);
        // Marks and slots lie on the top.
        assert!((top - height).abs() < 0.07, "{name} is {top} high");
        // Only a toroid has its pads beside it.
        let wide = if family == Family::Toroid { pad + 1.0 } else { x + 0.01 };
        assert!(
            min[0] >= -wide && max[0] <= wide && min[1] >= -y - 0.03 && max[1] <= y + 0.03,
            "{name} {min:?} {max:?}"
        );
    }
}

#[test]
fn the_wires_of_a_terminal_block_come_from_below_as_drawn() {
    let corners = [-2.5, -5.0, 12.5, 4.0];
    let pads = [("1", [0.0, 0.0]), ("2", [5.0, 0.0]), ("3", [10.0, 0.0])];
    let name = "TerminalBlock_RND:TerminalBlock_RND_205-00002_1x03_P5.00mm_Horizontal";
    let mesh = generic(&drawn(name, "", &rectangle(corners), corners, &pads), &layers())
        .unwrap()
        .mesh();
    let holes = mesh.pieces.iter().find(|p| p.colour == solid::colour::HOLE).unwrap();
    let front: Vec<_> = holes.vertices.iter().filter(|v| v.at[2] < 7.0).collect();
    assert!(
        front.iter().all(|v| (v.at[1] + 4.0).abs() < 0.03),
        "the footprint's y points down"
    );
    let near = |x: f32| front.iter().any(|v| (v.at[0] - x).abs() < 2.0);
    assert!(near(0.0) && near(5.0) && near(10.0));
}
