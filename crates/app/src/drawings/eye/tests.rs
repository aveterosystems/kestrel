use super::*;

#[test]
fn a_flight_keeps_what_both_ends_show_in_place() {
    let size = [1600, 900];
    let a = Camera {
        centre: [5e6, 7e6],
        scale: 2e-5,
        flipped: false,
    };
    let pixel = [300., 640.];
    let mut b = a;
    b.zoom(pixel, size, 12.);
    let there = a.to_board(pixel, size);
    for k in [0., 0.2, 0.5, 0.9, 1.] {
        let c = between(&a, &b, k);
        let now = c.to_pixel(there, size);
        assert!((now[0] - pixel[0]).hypot(now[1] - pixel[1]) < 0.1, "{k}: {now:?}");
        assert!((c.scale - 2e-5 * 12f64.powf(k)).abs() < 1e-9);
    }
    // With the same zoom at both ends it slides.
    let to = Camera {
        centre: [9e6, 7e6],
        ..a
    };
    assert_eq!(between(&a, &to, 0.25).centre, [6e6, 7e6]);
}

#[test]
fn a_fitted_view_stays_fitted_until_it_is_moved() {
    let mut eye = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
    eye.still = true;
    eye.next([1000, 600], 2.);
    let whole = eye.camera;
    assert_eq!(whole.centre, [50e6, 25e6]);
    eye.next([500, 300], 2.);
    assert!(eye.camera.scale < whole.scale);
    eye.pan([10., 0.]);
    let moved = eye.camera;
    eye.next([1000, 600], 2.);
    assert_eq!(eye.camera, moved);
    // Something already in view and large enough stays where it is, and the rest is brought in.
    eye.fit();
    eye.reveal(Rect::around([Point::mm(10., 10.), Point::mm(20., 20.)]), 60.);
    assert_eq!(eye.camera, whole);
    eye.reveal(Rect::around([Point::mm(200., 10.), Point::mm(201., 11.)]), 60.);
    assert_eq!(eye.camera.centre, [200.5e6, 10.5e6]);
    assert!((eye.camera.scale - 60. * 2. / 1e6).abs() < 1e-12);
}

#[test]
fn a_drawing_told_to_stay_is_where_it_was_in_the_window() {
    let mut eye = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
    eye.still = true;
    eye.next([1000, 600], 2.);
    eye.pan([10., 0.]);
    let (place, before) = (Point::mm(70., 20.), eye.camera);
    let was = eye.on_canvas(place);
    // A panel takes 100 off the left and 40 off the bottom, and goes away again.
    eye.stay([50., -20.]);
    eye.next([800, 520], 2.);
    let now = eye.on_canvas(place);
    assert!(
        (now[0] + 100. - was[0]).abs() < 1e-3 && (now[1] - was[1]).abs() < 1e-3,
        "{was:?} {now:?}"
    );
    assert_eq!(eye.camera.scale, before.scale);
    eye.stay([-50., 20.]);
    eye.next([1000, 600], 2.);
    let [x, y] = [0, 1].map(|i| eye.camera.centre[i] - before.centre[i]);
    assert!(x.hypot(y) < 1.);
    // All of it in view stays all in view.
    eye.fit();
    eye.stay([50., -20.]);
    assert!(eye.next([800, 520], 2.), "its new zoom is still to be shown");
    assert_eq!(eye.camera, eye.whole());
    assert!(!eye.next([800, 520], 2.));
}

#[test]
fn a_place_looked_into_while_out_of_sight_is_as_close_as_when_seen() {
    let board = Rect::around([Point::ZERO, Point::mm(100., 50.)]);
    let place = Rect::around([Point::mm(20., 20.), Point::mm(23., 23.)]);
    let sizes = [&[[1000, 600]][..], &[[1000, 600], [4, 600]], &[]];
    let [seen, hidden, never] = sizes.map(|before| {
        let mut eye = Eye::new(board);
        eye.still = true;
        before.iter().for_each(|size| _ = eye.next(*size, 2.));
        eye.look_into(place, 400.);
        eye.next([1000, 600], 2.);
        eye
    });
    assert!(seen.zoom().unwrap() > 10., "{:?}", seen.zoom());
    assert_eq!(hidden.camera, seen.camera);
    assert_eq!(never.camera, seen.camera);
    // On its way there it arrives at the same place, and once it is moved it stays where it was put.
    let mut eye = Eye::new(board);
    eye.next([4, 600], 2.);
    eye.look_into(place, 400.);
    eye.next([1000, 600], 2.);
    assert_eq!(eye.goal(), seen.camera);
    eye.pan([10., 0.]);
    let moved = eye.camera;
    eye.next([500, 600], 2.);
    assert_eq!(eye.camera, moved);
}

#[test]
fn turning_over_can_be_taken_back_on_the_way() {
    let mut eye = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
    assert!(!eye.turn_over(), "there is nothing to see yet");
    eye.next([1000, 600], 2.);
    let gone = |e: &mut Eye, k: f64| e.turning = Instant::now().checked_sub(Duration::from_secs_f64(k * TURN));
    assert_eq!(eye.width(), 1.);
    assert!(eye.turn_over() && eye.next([1000, 600], 2.));
    gone(&mut eye, 0.5);
    assert!(eye.width() < 0.1);
    // Past half way it goes back from where it is.
    gone(&mut eye, 0.8);
    let was = eye.width();
    assert!(eye.turn_over() && (eye.width() - was).abs() < 0.05 && eye.turned().is_some_and(|k| k < 0.3));
    gone(&mut eye, 1.);
    assert!(!eye.next([1000, 600], 2.) && eye.width() == 1.);
    eye.still = true;
    assert!(!eye.turn_over());
}

#[test]
fn only_what_lies_under_a_covered_corner_is_brought_to_the_middle() {
    let mut eye = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
    eye.still = true;
    eye.next([1000, 600], 2.);
    let whole = eye.camera;
    let around = |x: f64, y: f64| Rect::around([Point::mm(x - 1., y - 1.), Point::mm(x + 1., y + 1.)]);
    for (x, y) in [(50., 3.), (95., 45.)] {
        eye.bring_out_of_corner(around(x, y), [100., 100.]);
        assert_eq!(eye.camera, whole);
    }
    eye.bring_out_of_corner(around(95., 3.), [100., 100.]);
    assert_eq!((eye.camera.centre, eye.camera.scale), ([95e6, 3e6], whole.scale));
}
