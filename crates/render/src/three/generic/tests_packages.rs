//! Transistor packages, cans and axial parts: which side is up and where the leads go, against KiCad's own models of
//! the same packages and the makers' drawings.

use ecad_model::to_mm;

use super::{
    solid::colour,
    tests::layers,
    tests_outlined::{drawn, rectangle},
    *,
};

/// The box of what a model has in one colour from a height on, as the footprint is drawn but with y pointing up.
fn reach(generic: &Generic, colour: ecad_step::Colour, above: f32) -> [[f32; 3]; 2] {
    let mesh = generic.mesh();
    let of = mesh.pieces.iter().filter(|p| p.colour == colour);
    let points = of
        .flat_map(|p| p.vertices.iter().map(|v| v.at))
        .filter(|p| p[2] > above);
    points.fold([[f32::MAX; 3], [f32::MIN; 3]], |[min, max], p| {
        [[0, 1, 2].map(|i| min[i].min(p[i])), [0, 1, 2].map(|i| max[i].max(p[i]))]
    })
}

fn row(pitch: f64) -> Vec<(&'static str, [f64; 2])> {
    vec![("1", [0.0, 0.0]), ("2", [pitch, 0.0]), ("3", [2.0 * pitch, 0.0])]
}

fn built(name: &str, body: [f64; 4], pads: &[(&str, [f64; 2])]) -> Generic {
    let around = pads.iter().fold(body, |[l, t, r, b], (_, [x, y])| {
        [l.min(x - 1.0), t.min(y - 1.0), r.max(x + 1.0), b.max(y + 1.0)]
    });
    let part = drawn(name, "", &rectangle(body), around, pads);
    let generic = generic(&part, &layers()).unwrap_or_else(|| panic!("{name} is a block"));
    assert_eq!(
        (generic.fit.on_pads, generic.fit.inside_courtyard),
        (pads.len(), Some(true)),
        "{name}"
    );
    generic
}

#[test]
fn a_standing_transistor_has_its_tab_at_the_top_as_drawn() {
    // The leads of a TO-247 are so near its middle that its outline cannot tell its back from its front.
    let cases = [
        (
            "Package_TO_SOT_THT:TO-220-3_Vertical",
            2.54,
            [-2.46, -3.15, 7.54, 1.25],
            19.2,
        ),
        (
            "Package_TO_SOT_THT:TO-247-3_Vertical",
            5.45,
            [-2.5, -2.5, 13.4, 2.5],
            24.0,
        ),
    ];
    for (name, pitch, body, top) in cases {
        let generic = built(name, body, &row(pitch));
        assert_eq!(to_mm(generic.sizes.height), top, "{name}");
        // Over the leads there is no metal but the tab.
        let [min, max] = reach(&generic, colour::TIN, 5.0);
        assert!(
            (f64::from(max[1]) + body[1]).abs() < 0.01 && min[1] > 0.5,
            "{name}: {min:?} to {max:?}"
        );
    }
}

#[test]
fn a_lying_transistor_has_its_metal_where_its_name_says() {
    for (name, body, up) in [
        (
            "Package_TO_SOT_THT:TO-220-3_Horizontal_TabDown",
            [-2.46, -19.46, 7.54, 0.0],
            false,
        ),
        (
            "Package_TO_SOT_THT:TO-220-3_Horizontal_TabUp",
            [-2.46, 0.0, 7.54, 19.46],
            true,
        ),
    ] {
        let generic = built(name, body, &row(2.54));
        assert_eq!(to_mm(generic.sizes.height), 4.5);
        let far = |z: [f32; 3]| if up { -z[1] } else { z[1] };
        let mesh = generic.mesh();
        let tin = mesh.pieces.iter().find(|p| p.colour == colour::TIN).unwrap();
        let tab: Vec<f32> = tin
            .vertices
            .iter()
            .filter(|v| far(v.at) > 15.0)
            .map(|v| v.at[2])
            .collect();
        let (low, high) = tab
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(*z), b.max(*z)));
        let expected = if up { (3.23, 4.5) } else { (0.0, 1.27) };
        assert!(
            (low - expected.0).abs() < 0.01 && (high - expected.1).abs() < 0.01,
            "{name}: {low} to {high}"
        );
    }
}

#[test]
fn the_tab_of_a_can_is_beside_lead_1_and_away_from_lead_2() {
    let circle =
        "(fp_circle (center 2.54 0) (end 6.79 0) (stroke (width 0.1) (type solid)) (fill no) (layer \"F.Fab\"))";
    let pads = [("1", [0.0, 0.0]), ("2", [2.54, 2.54]), ("3", [5.08, 0.0])];
    let around = [-3.0, -5.5, 8.0, 5.5];
    let part = drawn("Package_TO_SOT_THT:TO-5-3", "", circle, around, &pads);
    let generic = generic(&part, &layers()).unwrap();
    assert_eq!((generic.family, generic.fit.on_pads), (Family::MetalCan, 3));
    let mesh = generic.mesh();
    let can = mesh.pieces.iter().find(|p| p.colour == colour::BAND).unwrap();
    let from_middle = can.vertices.iter().map(|v| [v.at[0] - 2.54, v.at[1]]);
    let tab: Vec<_> = from_middle.filter(|[x, y]| x.hypot(*y) > 4.3).collect();
    // Lead 2 is below as drawn, so the tab is above and to the left.
    assert!(
        !tab.is_empty() && tab.iter().all(|[x, y]| *x < 0.0 && *y > 0.0),
        "{tab:?}"
    );
}

#[test]
fn a_standing_diode_is_over_the_pad_that_its_circle_is_around() {
    let name = "Diode_THT:D_DO-41_SOD81_P3.81mm_Vertical_CathodeUp";
    let shapes = "(fp_circle (center 3.81 0) (end 5.16 0) (stroke (width 0.1) (type solid)) (fill no) (layer \"F.Fab\"))\
        (fp_line (start 0 0) (end 3.81 0) (stroke (width 0.1) (type solid)) (layer \"F.Fab\"))";
    let pads = [("1", [0.0, 0.0]), ("2", [3.81, 0.0])];
    let part = drawn(
        name,
        "length*diameter=5.2*2.7mm^2",
        shapes,
        [-1.2, -1.6, 5.4, 1.6],
        &pads,
    );
    let generic = generic(&part, &layers()).unwrap();
    assert_eq!(generic.source, Source::Outline(Height::Written));
    assert_eq!((generic.fit.on_pads, generic.fit.inside_courtyard), (2, Some(true)));
    let [min, max] = reach(&generic, colour::BODY, 0.0);
    assert!(
        (min[0] - 2.46).abs() < 0.02 && (max[0] - 5.16).abs() < 0.02,
        "{min:?} to {max:?}"
    );
    assert!((max[2] - min[2] - 5.2).abs() < 0.01);
    // Its cathode, pad 1, is the lead that comes down beside it, so the band is at the top.
    assert!(reach(&generic, colour::BAND, 0.0)[0][2] > 3.5);
}
