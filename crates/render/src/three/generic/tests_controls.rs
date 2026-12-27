//! Parts whose shape comes from more than one rectangle or circle in the drawing: controls and switches.

use ecad_model::to_mm;

use super::{
    tests::{layers, placed},
    tests_outlined::{drawn, rectangle},
    *,
};

fn circle(x: f64, y: f64, radius: f64) -> String {
    let end = x + radius;
    format!(
        "(fp_circle (center {x} {y}) (end {end} {y}) (stroke (width 0.1) (type solid)) (fill no) (layer \"F.Fab\"))"
    )
}

/// Builds a part from its drawing and three pins in a row across the top, and checks what holds for all of them.
fn built(name: &str, corners: [f64; 4], body: &str, family: Family, height: f64) -> Generic {
    let pads = [("1", [-2.5, 0.0]), ("2", [0.0, 0.0]), ("3", [2.5, 0.0])];
    let part = generic(&placed(drawn(name, "", body, corners, &pads), 0.0, false), &layers()).unwrap();
    assert_eq!(part.family, family, "{name}");
    assert_eq!(to_mm(part.sizes.height), height, "{name}");
    assert_eq!((part.fit.on_pads, part.fit.leads), (3, 3), "{name}");
    assert_eq!(part.fit.inside_courtyard, Some(true), "{name}");
    part
}

/// The box around the triangles of a model that have a corner in a range of y.
fn between(part: &Generic, from: f64, to: f64) -> [[f64; 2]; 3] {
    let solid = part.solid();
    let mut reach = [[f64::MAX, f64::MIN]; 3];
    for (_, triangle) in solid.triangles() {
        let y = triangle.iter().map(|p| f64::from(p[1])).sum::<f64>() / 3.0;
        if y < from || y > to {
            continue;
        }
        for (axis, corner) in triangle.iter().flat_map(|p| [(0, p[0]), (1, p[1]), (2, p[2])]) {
            let [low, high] = reach[axis];
            reach[axis] = [low.min(corner.into()), high.max(corner.into())];
        }
    }
    reach
}

#[test]
fn the_shaft_of_a_lying_potentiometer_points_where_it_is_drawn() {
    // The body around the pins, and a shaft of 6 mm for another 15 mm below it.
    let body = rectangle([-5.0, -1.0, 5.0, 6.0]) + &rectangle([-3.0, 6.0, 3.0, 21.0]);
    let name = "Potentiometer_THT:Potentiometer_X_Single_Horizontal";
    let part = built(name, [-5.0, -1.0, 5.0, 21.0], &body, Family::Potentiometer, 10.0);
    assert_eq!(part.turn.out([0.0, -1.0]), [0.0, -1.0]);
    // The front 15 of the 22 mm are the shaft, half way up the body.
    let [x, _, z] = between(&part, -12.0, 3.0);
    assert!((x[1] - x[0] - 6.0).abs() < 0.1, "{x:?}");
    assert!((z[0] - 2.0).abs() < 0.1 && (z[1] - 8.0).abs() < 0.1, "{z:?}");
}

#[test]
fn a_shaft_and_a_screw_stand_where_their_circle_is_drawn() {
    let corners = [-5.0, -1.0, 5.0, 11.0];
    let body = rectangle(corners) + &circle(1.0, 6.0, 3.0);
    let name = "Rotary_Encoder:RotaryEncoder_X_Vertical_H20mm";
    let part = built(name, corners, &body, Family::RotaryEncoder, 20.0);
    let top = |part: &Generic| {
        let solid = part.solid();
        let height = to_mm(part.sizes.height) - 0.03;
        let high = solid
            .triangles()
            .map(|(_, t)| t)
            .filter(|t| t.iter().all(|p| f64::from(p[2]) > height));
        let x: Vec<f64> = high.flatten().map(|p| f64::from(p[0])).collect();
        (
            x.iter().copied().fold(f64::MAX, f64::min),
            x.iter().copied().fold(f64::MIN, f64::max),
        )
    };
    // The pins are at the top as drawn and at the back of the package, so x keeps its sign.
    let (low, high) = top(&part);
    assert!((low + 2.0).abs() < 0.1 && (high - 4.0).abs() < 0.1, "{low} {high}");

    let body = rectangle(corners) + &circle(-3.0, 9.0, 1.0);
    let name = "Potentiometer_THT:Potentiometer_Bourns_3386P_Vertical";
    let (low, high) = top(&built(name, corners, &body, Family::Trimmer, 4.83));
    assert!((low + 4.0).abs() < 0.1 && (high + 2.0).abs() < 0.1, "{low} {high}");
}

#[test]
fn switches_have_the_height_and_the_lever_of_their_kind() {
    let corners = [-6.0, -2.0, 6.0, 2.0];
    let body = rectangle(corners) + &rectangle([-3.0, -1.0, 3.0, 1.0]);
    let slide = built(
        "Button_Switch_THT:SW_Slide_SPDT_X",
        corners,
        &body,
        Family::SlideSwitch,
        7.0,
    );
    assert_eq!(slide.drawing.window([12.0, 4.0]), Some([[-3.0, -1.0], [3.0, 1.0]]));
    let corners = [-6.35, -6.35, 6.35, 6.35];
    let body = rectangle(corners);
    built(
        "Button_Switch_Keyboard:SW_Cherry_MX_1.00u_PCB",
        corners,
        &body,
        Family::KeySwitch,
        15.2,
    );
    built(
        "Button_Switch_THT:SW_PUSH-12mm",
        corners,
        &body,
        Family::TactileSwitch,
        7.3,
    );
    built(
        "Button_Switch_THT:SW_NKK_GW12LJP",
        corners,
        &body,
        Family::RockerSwitch,
        9.0,
    );
}
