//! Inductors, and parts whose names give no size: their bodies are as KiCad draws them.

use ecad_model::to_mm;

use super::{
    solid::colour,
    tests::layers,
    tests_families::{Land, stands},
    tests_outlined::{drawn, rectangle},
    *,
};

const THROUGH: [f64; 2] = [2.0, 2.0];

#[test]
fn a_ring_stands_or_lies_as_it_is_drawn() {
    let pins: [Land; 2] = [("1", [0.0, 0.0], THROUGH, true), ("2", [0.0, 5.6], THROUGH, true)];
    let name = "Inductor_THT:L_Toroid_Vertical_L14.7mm_W8.6mm_P5.58mm";
    let ring = stands(name, [-7.35, -1.5, 7.35, 7.1], &pins, Family::Toroid, 15.2);
    assert_eq!(ring.form, Form::Upright);
    let solid = ring.solid();
    // Seen from the front it is round, so near its top there is only its middle.
    let top = solid.triangles().flat_map(|(_, t)| t).filter(|p| p[2] > 14.5);
    let wide = top.map(|p| p[0].abs()).fold(0.0, f32::max);
    assert!((0.5..4.0).contains(&wide), "{wide}");
    let pins: [Land; 2] = [("1", [-11.0, 0.0], THROUGH, true), ("2", [11.0, 0.0], THROUGH, true)];
    let name = "Inductor_THT:L_Toroid_Horizontal_D25.4mm_H11mm";
    let ring = stands(name, [-12.7, -12.7, 12.7, 12.7], &pins, Family::Toroid, 11.0);
    assert_eq!(ring.form, Form::Flat);
}

#[test]
fn a_choke_has_a_winding_for_each_line() {
    let at = [
        [-15.0, 10.0],
        [-15.0, -10.0],
        [15.0, 10.0],
        [15.0, -10.0],
        [0.0, 17.0],
        [0.0, -17.0],
    ];
    let numbers = ["1", "2", "3", "4", "5", "6"];
    let pins: Vec<Land> = numbers
        .into_iter()
        .zip(at)
        .map(|(n, at)| (n, at, THROUGH, true))
        .collect();
    let body = [-25.5, -25.5, 25.5, 25.5];
    let choke = stands(
        "Inductor_THT:L_CommonMode_VAC_T60405-S6123-X140",
        body,
        &pins,
        Family::Toroid,
        33.0,
    );
    let wound = |generic: &Generic| {
        let solid = generic.solid();
        let top = 32.9..33.1;
        let wires = solid
            .triangles()
            .filter(|(c, t)| *c == colour::COPPER && t.iter().all(|p| top.contains(&f64::from(p[2]))));
        // Two triangles are the top of one turn.
        wires.count() / 2
    };
    // 32 turns less those left out make three equal windings with a gap after each.
    assert_eq!(wound(&choke), 27);
}

#[test]
fn an_axial_inductor_is_as_long_as_its_description_says() {
    let text = "L_Axial, length*diameter=20.32*12.07mm^2";
    let body = rectangle([4.1, -6.05, 24.4, 6.05]);
    let pads = [("1", [0.0, 0.0]), ("2", [28.5, 0.0])];
    let name = "Inductor_THT:L_Axial_L20.3mm_D12.1mm_P28.50mm_Horizontal";
    let part = drawn(name, text, &body, [-1.0, -6.05, 29.5, 6.05], &pads);
    let part = generic(&part, &layers()).unwrap();
    assert_eq!(part.family, Family::AxialInductor);
    assert!((to_mm(part.sizes.length) - 20.3).abs() < 0.05);
    assert_eq!((part.fit.on_pads, part.fit.inside_courtyard), (2, Some(true)));
    let name = "Inductor_THT:L_Axial_L20.3mm_D12.1mm_P7.62mm_Vertical";
    let pads = [("1", [0.0, 0.0]), ("2", [7.62, 0.0])];
    let part = drawn(
        name,
        text,
        &rectangle([-6.05, -6.05, 7.62, 6.05]),
        [-6.05, -6.05, 8.6, 6.05],
        &pads,
    );
    let part = generic(&part, &layers()).unwrap();
    assert!(to_mm(part.sizes.height) > 20.3, "{:?}", part.sizes);
}

#[test]
fn a_body_without_a_size_in_its_name_is_as_large_as_it_is_drawn() {
    // Its pads are 4.3 mm wide under a body of 8 by 8 mm, which only the drawing shows.
    let flat = [2.4, 4.3];
    let lands: [Land; 2] = [("1", [-2.8, 0.0], flat, false), ("2", [2.8, 0.0], flat, false)];
    let body = [-4.0, -4.0, 4.0, 4.0];
    let part = stands("Inductor_SMD:L_Any_SRN8040", body, &lands, Family::PowerInductor, 4.0);
    assert_eq!(to_mm(part.sizes.width), 8.0);
    // A name can give the shorter side first.
    let lands: [Land; 4] = [
        ("1", [-2.5, -3.0], [1.4, 1.8], false),
        ("2", [-2.5, 3.0], [1.4, 1.8], false),
        ("3", [2.5, 3.0], [1.4, 1.8], false),
        ("4", [2.5, -3.0], [1.4, 1.8], false),
    ];
    let name = "Oscillator:Oscillator_SMD_Any-4Pin_9.0x5.0mm";
    stands(name, [-4.5, -2.5, 4.5, 2.5], &lands, Family::Crystal, 1.0);
}

#[test]
fn a_crystal_can_lies_in_front_of_its_leads() {
    let body = rectangle([-1.0, 2.0, 1.0, 8.0]);
    let pads = [("1", [-0.95, 0.0]), ("2", [0.95, 0.0])];
    let part = drawn(
        "Crystal:Crystal_DS26_D2.0mm_L6.0mm_Horizontal",
        "",
        &body,
        [-2.0, -1.0, 2.0, 8.0],
        &pads,
    );
    let part = generic(&part, &layers()).unwrap();
    assert_eq!(part.family, Family::CylinderCrystal);
    assert_eq!((part.fit.on_pads, part.fit.inside_courtyard), (2, Some(true)));
    assert!((to_mm(part.sizes.height) - 2.1).abs() < 0.01);
}
