use ecad_model::Point;

use super::*;

const SIZE: [u32; 2] = [1600, 1000];

fn close(a: [f64; 2], b: [f64; 2], by: f64) {
    assert!((a[0] - b[0]).abs() < by && (a[1] - b[1]).abs() < by, "{a:?} {b:?}");
}

#[test]
fn straight_down_is_the_2d_picture() {
    for flipped in [false, true] {
        for lens in [0.0, LENS] {
            let flat = camera::Camera {
                centre: [81e6, -23e6],
                scale: 3e-5,
                flipped,
            };
            let z = if flipped { -0.8e6 } else { 0.8e6 };
            let c = Camera::over(&flat, z, lens);
            for p in [Point::mm(80.0, -20.0), Point::mm(100.0, -40.0), Point::mm(61.7, -9.3)] {
                let at = c.to_pixel([p.x as f64, p.y as f64, z], SIZE).unwrap();
                close(at, flat.to_pixel(p, SIZE), 1e-6);
            }
            let back = c.flat(z);
            assert_eq!(back.flipped, flipped);
            assert!((back.centre[0] - flat.centre[0]).abs() < 1e-3 && (back.scale - flat.scale).abs() < 1e-15);
        }
    }
}

#[test]
fn named_faces_look_the_right_way() {
    let towards = |f: Face| {
        let [azimuth, tilt] = f.angles();
        basis(looking(azimuth, tilt)).map(|v| v.round().to_array())
    };
    // y points down on the board, so the front is where y is large.
    assert_eq!(
        towards(Face::Front),
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]
    );
    assert_eq!(towards(Face::Right)[2], [1.0, 0.0, 0.0]);
    assert_eq!(towards(Face::Left)[2], [-1.0, 0.0, 0.0]);
    assert_eq!(towards(Face::Back)[2], [0.0, -1.0, 0.0]);
    assert_eq!(
        towards(Face::Bottom),
        [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]]
    );
}

#[test]
fn what_is_held_stays_under_the_pointer() {
    for lens in [0.0, LENS] {
        let mut c = Camera::over(
            &camera::Camera {
                centre: [0.0, 0.0],
                scale: 2e-5,
                flipped: false,
            },
            0.0,
            lens,
        );
        let held = [13e6, 7e6, 0.8e6];
        c.look(0.3, 0.9, [0.0; 3]);
        let before = c.to_pixel(held, SIZE).unwrap();
        c.zoom(held, 2.7);
        close(c.to_pixel(held, SIZE).unwrap(), before, 1e-6);
        c.orbit(0.8, -0.4, held);
        close(c.to_pixel(held, SIZE).unwrap(), before, 1e-6);
        assert!((c.angles()[0] - 1.1).abs() < 1e-9 && (c.angles()[1] - 0.5).abs() < 1e-9);
        c.pan([40.0, -25.0], held, SIZE);
        close(
            c.to_pixel(held, SIZE).unwrap(),
            [before[0] + 40.0, before[1] - 25.0],
            1e-6,
        );
        let on = c.on(c.to_pixel(held, SIZE).unwrap(), SIZE, held[2]).unwrap();
        assert!((0..3).all(|i| (on[i] - held[i]).abs() < 1e-2), "{on:?}");
    }
}

#[test]
fn fit_shows_everything() {
    let volume = Volume {
        min: [10e6, 20e6, -3e6],
        max: [170e6, 90e6, 12e6],
    };
    for face in [Face::Top, Face::Front, Face::Corner, Face::Bottom, Face::Left] {
        for lens in [0.0, LENS] {
            let c = Camera::fit(&volume, face, SIZE, 50.0, lens);
            let mut least = f64::MAX;
            for p in volume.corners() {
                let [x, y] = c.to_pixel(p, SIZE).unwrap();
                let room = x.min(SIZE[0] as f64 - x).min(y).min(SIZE[1] as f64 - y);
                least = least.min(room);
            }
            assert!((49.0..52.0).contains(&least), "{face:?} {lens} {least}");
        }
    }
}

#[test]
fn a_move_ends_where_it_should() {
    let volume = Volume {
        min: [0.0; 3],
        max: [100e6, 50e6, 1e6],
    };
    let a = Camera::fit(&volume, Face::Top, SIZE, 50.0, LENS);
    let b = Camera::fit(&volume, Face::Bottom, SIZE, 50.0, LENS);
    assert_eq!(a.towards(&b, 0.0).centre, a.centre);
    assert_eq!(a.towards(&b, 1.0), b);
    // Half way over, the board stands on its side and up is still up.
    let [_, up, to] = a.towards(&b, 0.5).axes();
    assert!(up[1] < -0.999 && to[2].abs() < 1e-3, "{up:?} {to:?}");
}
