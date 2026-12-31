use super::*;

#[test]
fn a_sheet_has_a_hole_where_there_is_no_value() {
    let mut values = [0.5; 12];
    values[5] = f32::NAN;
    let sheet = Sheet {
        corner: [1e6, 2e6],
        step: 1e6,
        columns: 4,
        values: &values,
        height: 5e6,
        below: true,
        contour: 0.0,
    };
    let mesh = flat(&sheet, [0.0; 2], -6.0);
    // Four of the six squares touch the sample that is missing.
    assert_eq!(mesh.indices.len(), 2 * 6);
    assert_eq!(mesh.corners[11].at, [4.0, 4.0, -6.0]);
    assert_eq!(mesh.corners[11].stands, -1.0);
}

#[test]
fn a_doughnut_is_as_far_out_as_the_sine_of_its_angle() {
    let doughnut = Doughnut {
        middle: [3e6, 4e6],
        axis: [0.6, 0.0, 0.8],
        radius: 10e6,
    };
    let mesh = round(&doughnut, [1e6, 1e6]);
    let axis = glam::Vec3::new(0.6, 0.0, 0.8);
    for corner in &mesh.corners {
        let out = glam::Vec3::from(corner.at) - glam::Vec3::new(2.0, 3.0, 0.0);
        let sine = (1.0 - corner.value * corner.value).max(0.0).sqrt();
        assert!((out.length() - 10.0 * sine).abs() < 1e-3, "{corner:?}");
        assert!((out.dot(axis) - out.length() * corner.value).abs() < 1e-3, "{corner:?}");
        assert!((glam::Vec3::from(corner.normal).length() - 1.0).abs() < 1e-3);
    }
    // Neighbours lie in the surface that the normal is square to.
    let row = ROUND as usize + 1;
    for i in (row..mesh.corners.len() - row).filter(|i| i % row != 0) {
        let [a, b] = [i - row, i + row].map(|k| glam::Vec3::from(mesh.corners[k].at));
        let normal = glam::Vec3::from(mesh.corners[i].normal);
        assert!((b - a).normalize().dot(normal).abs() < 0.01, "{i}");
    }
}
