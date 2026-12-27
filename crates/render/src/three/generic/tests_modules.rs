//! Batteries, modules, displays, sensors and heatsinks: each stands on its pads and shows what tells it apart.

use ecad_model::to_mm;

use super::{
    solid::colour,
    tests::layers,
    tests_families::{Land, stands, two_rows},
    tests_outlined::{drawn, rectangle},
    *,
};

/// The box around the triangles of one colour that lie above `over`, as `[low, high]` of each axis.
fn seen(generic: &Generic, wanted: ecad_step::Colour, over: f64) -> [[f64; 2]; 3] {
    let mut reach = [[f64::MAX, f64::MIN]; 3];
    let solid = generic.solid();
    for (_, triangle) in solid
        .triangles()
        .filter(|(c, t)| *c == wanted && t.iter().all(|p| f64::from(p[2]) >= over))
    {
        for p in triangle {
            for (axis, at) in p.into_iter().enumerate() {
                reach[axis] = [reach[axis][0].min(at.into()), reach[axis][1].max(at.into())];
            }
        }
    }
    reach
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

#[test]
fn batteries_and_boxed_parts_stand_on_their_pins() {
    let body = [-10.0, -4.0, 10.0, 4.0];
    let pins: [Land; 2] = [
        ("1", [-7.5, 0.0], [2.0, 2.0], true),
        ("2", [7.5, 0.0], [2.0, 2.0], true),
    ];
    for (name, family, height) in [
        ("Varistor:RV_Rect_V25S_H9mm", Family::Varistor, 9.0),
        ("Capacitor_THT:C_Rect_L20.0mm_W8.0mm_H14mm", Family::FilmCapacitor, 14.0),
        ("Sensor_Current:LEM_X_H12mm", Family::CurrentSensor, 12.0),
        ("Display:Any_H6mm", Family::Display, 6.0),
        ("Module:Any_H8mm", Family::BoardModule, 8.0),
        ("Sensor:Any_H5mm", Family::Sensor, 5.0),
    ] {
        stands(name, body, &pins, family, height);
    }
    let body = [-40.0, -10.0, 40.0, 10.0];
    let pins: [Land; 2] = [
        ("1", [-36.0, 0.0], [3.0, 3.0], true),
        ("2", [36.0, 0.0], [3.0, 3.0], true),
    ];
    let holder = "Battery:BatteryHolder_MPD_BH-18650-PC";
    stands(holder, body, &pins, Family::BatteryHolder, 21.31);
}

#[test]
fn a_radio_module_lies_on_its_pads_with_its_antenna_clear_of_the_can() {
    let body = [-9.0, -12.75, 9.0, 12.75];
    let lands = two_rows(17.5, 10.0, [2.0, 0.9], false);
    let part = stands("RF_Module:ESP32-WROOM-32D", body, &lands, Family::RadioModule, 3.1);
    // The can leaves a strip of the board free for the antenna.
    let [x, y, z] = seen(&part, colour::TIN, 1.0);
    assert!(near(z[1], 3.1), "{z:?}");
    let area = (x[1] - x[0]) * (y[1] - y[0]);
    assert!(area > 18.0 * 25.5 * 0.35 && area < 18.0 * 25.5 * 0.9, "{area}");
}

#[test]
fn a_shield_has_a_foot_on_each_of_its_pads() {
    let lands = [
        ("1", [0.0, -7.5], [15.0, 1.0], false),
        ("1", [0.0, 7.5], [15.0, 1.0], false),
        ("1", [-7.5, 0.0], [1.0, 13.0], false),
        ("1", [7.5, 0.0], [1.0, 13.0], false),
    ];
    let body = [-7.5, -7.5, 7.5, 7.5];
    let part = stands("RF_Shielding:Laird_Technologies_Any", body, &lands, Family::Shield, 3.0);
    assert_eq!(part.fit.leads, 4);
}

#[test]
fn a_segment_display_shows_as_many_digits_as_fit_in_its_body() {
    // KiCad's outlines of one digit and of four, their rows of pins, and the way the digits lie beside each other.
    for (across, along, rows, digits) in [(12.8, 40.2, 10.16, 4), (12.0, 18.0, 10.0, 1)] {
        let (x, y) = (across / 2.0, along / 2.0);
        let numbers = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
        let pin = |i: usize| {
            let side = if i < 5 { -1.0 } else { 1.0 };
            let at = [side * rows / 2.0, side * ((i % 5) as f64 - 2.0) * 2.54];
            (numbers[i], at, [1.5, 1.5], true)
        };
        let lands: Vec<Land> = (0..10).map(pin).collect();
        let part = stands(
            "Display_7Segment:Any_H7mm",
            [-x, -y, x, y],
            &lands,
            Family::SegmentDisplay,
            7.0,
        );
        // Seven bars and a point for each digit, of two triangles on each of six sides.
        let solid = part.solid();
        let lit = solid.triangles().filter(|(c, _)| c[0] > 0.8 && c[1] < 0.2).count();
        assert_eq!(lit, digits * 8 * 12, "{across} by {along}");
    }
}

#[test]
fn a_heatsink_has_the_profile_that_is_drawn() {
    // A plate 2 mm thick with a fin at each end.
    let corners = [
        [-10.0, 0.0],
        [10.0, 0.0],
        [10.0, 8.0],
        [8.0, 8.0],
        [8.0, 2.0],
        [-8.0, 2.0],
        [-8.0, 8.0],
        [-10.0, 8.0],
    ];
    let lines: String = (0..corners.len())
        .map(|i| {
            let ([a, b], [c, d]) = (corners[i], corners[(i + 1) % corners.len()]);
            format!("(fp_line (start {a} {b}) (end {c} {d}) (stroke (width 0.1) (type solid)) (layer \"F.Fab\"))")
        })
        .collect();
    let pads = [("1", [-9.0, 1.0]), ("1", [9.0, 1.0])];
    let part = drawn(
        "Heatsink:Heatsink_Any_H30mm",
        "",
        &lines,
        [-10.0, 0.0, 10.0, 8.0],
        &pads,
    );
    let part = generic(&part, &layers()).unwrap();
    assert_eq!((part.family, to_mm(part.sizes.height)), (Family::Heatsink, 30.0));
    assert_eq!(part.fit.inside_courtyard, Some(true));
    // The area seen from above is that of the profile, not of the box around it.
    let solid = part.solid();
    let top: f64 = solid
        .triangles()
        .filter(|(_, t)| t.iter().all(|p| (f64::from(p[2]) - 30.0).abs() < 1e-3))
        .map(|(_, [a, b, c])| f64::from((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0)
        .sum();
    assert!((top - 64.0).abs() < 0.1, "{top}");
}

#[test]
fn the_tube_of_a_pressure_sensor_points_where_it_is_drawn() {
    let body = rectangle([-6.0, -6.0, 6.0, 6.0]) + &rectangle([-1.5, -12.0, 1.5, -6.0]);
    let pads = [
        ("1", [-5.0, -4.0]),
        ("2", [5.0, -4.0]),
        ("3", [-5.0, 4.0]),
        ("4", [5.0, 4.0]),
    ];
    let part = drawn("Sensor_Pressure:Any_H7mm", "", &body, [-6.0, -12.0, 6.0, 6.0], &pads);
    let part = generic(&part, &layers()).unwrap();
    assert_eq!(part.family, Family::PressureSensor);
    assert_eq!(part.turn.out([0.0, -1.0]), [0.0, 1.0]);
    let solid = part.solid();
    let tip = solid.triangles().flat_map(|(_, t)| t).filter(|p| p[1] < -4.0);
    let wide = tip.map(|p| f64::from(p[0].abs())).fold(0.0, f64::max);
    assert!(near(wide, 1.5), "{wide}");
}
