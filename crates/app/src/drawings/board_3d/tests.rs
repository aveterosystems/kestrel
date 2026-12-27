use std::{f64::consts::PI, time::Instant};

use ecad_model::{Point, Rect};
use ecad_render::{
    Camera as Flat2,
    three::{Axis, Camera, Face, LENS, Library, Scene as Scene3},
};
use gpui::{App, Bounds, Modifiers, MouseButton, TestAppContext, point, px, size};

use crate::{
    drawings::{
        DrawingId,
        board::SharedBoardOnCard,
        board_3d::{
            Board3dDraw,
            cube::{FACES, cube, inside},
            draw::{Look3d, Stage},
            eye::Eye3d,
            portrait::cut_out,
        },
        eye::MARGIN,
    },
    workspace::Workspace,
};

const SIZE: [u32; 2] = [1000, 700];

/// The drawing without a graphics card, as far as looking at it goes.
fn drawing() -> Board3dDraw {
    let scene = crate::example::design().scene;
    let mut d = Board3dDraw::new(scene.clone(), Library::default(), SharedBoardOnCard::default());
    let solid = Scene3::build(scene);
    (d.eye.volume, d.eye.faces, d.eye.size) = (solid.volume(), solid.faces(), SIZE);
    d
}

fn settle(eye: &mut Eye3d) {
    let from = Instant::now();
    while eye.next(SIZE, 1.) {
        assert!(from.elapsed().as_secs() < 5);
    }
}

fn all_seen(eye: &Eye3d) -> bool {
    let seen = |c| {
        let p = eye.camera.to_pixel(c, SIZE);
        p.is_some_and(|p| (0..2).all(|i| (0. ..f64::from(SIZE[i])).contains(&p[i])))
    };
    eye.volume.corners().into_iter().all(seen)
}

#[test]
fn a_small_view_is_still_filled() {
    // The picture of a part's model in the smallest window, on a screen with two pixels to a point.
    let small = [506, 172];
    let mut eye = drawing().eye;
    eye.next(small, 2.);
    let corners = eye.volume.corners().into_iter();
    let heights: Vec<f64> = corners
        .map(|c| eye.camera.to_pixel(c, small).expect("in front of the camera")[1])
        .collect();
    let [top, bottom] = [
        heights.iter().copied().fold(f64::MAX, f64::min),
        heights.iter().copied().fold(0., f64::max),
    ];
    assert!(top >= 0. && bottom <= 172., "{top} {bottom}");
    assert!(bottom - top > 172. * 0.6, "only {} of 172 pixels", bottom - top);
}

#[test]
fn it_tilts_up_from_the_flat_drawing_and_lies_down_on_it_again() {
    for flipped in [false, true] {
        let mut d = drawing();
        let flat = Flat2::fit(d.scene.outline, SIZE, MARGIN, flipped);
        d.enter(Some(flat));
        assert_eq!(d.opacity(), 0.);
        d.arrive(Some(flat));
        // It begins just where the flat drawing is.
        d.eye.next(SIZE, 1.);
        for p in [d.scene.outline.min, d.scene.outline.max] {
            let z = d.eye.faces[usize::from(flipped)];
            let [a, b] = [
                d.eye.camera.to_pixel([p.x as f64, p.y as f64, z], SIZE).unwrap(),
                flat.to_pixel(p, SIZE),
            ];
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 2., "{a:?} {b:?}");
        }
        settle(&mut d.eye);
        assert!(all_seen(&d.eye) && d.opacity() == 1.);
        assert_eq!(d.eye.below(), flipped);
        let tilt = d.eye.camera.angles()[1];
        assert!((0.5..PI - 0.5).contains(&tilt), "{tilt}");

        d.leave(Some(flat));
        assert!(matches!(d.stage, Stage::Going));
        settle(&mut d.eye);
        let back = d.eye.camera.flat(d.eye.faces[usize::from(flipped)]);
        assert!((back.scale / flat.scale - 1.).abs() < 1e-6 && back.flipped == flipped);
        assert!((0..2).all(|i| (back.centre[i] - flat.centre[i]).abs() < 10.));
    }
    // Reduced motion goes there and back at once.
    let mut d = drawing();
    (d.look.still, d.eye.still) = (true, true);
    d.arrive(None);
    assert!(d.opacity() == 1. && all_seen(&d.eye));
    d.leave(Some(Flat2::fit(d.scene.outline, SIZE, MARGIN, false)));
    assert_eq!(d.opacity(), 0.);
}

#[test]
fn the_view_turns_over_and_brings_things_in() {
    let mut design = drawing();
    design.eye.still = true;
    design.eye.face_on(Face::Corner);
    let was = design.eye.camera.angles();
    design.eye.turn_over();
    assert!(design.eye.below() && all_seen(&design.eye));
    design.eye.turn_over();
    let now = design.eye.camera.angles();
    assert!(
        !design.eye.below() && (0..2).all(|i| (now[i] - was[i]).abs() < 1e-9),
        "{was:?} {now:?}"
    );
    // What can be seen well already stays where it is, and the rest is brought to the middle.
    let r = design.scene.outline;
    let camera = design.eye.camera;
    design.eye.reveal(r);
    assert_eq!(design.eye.camera, camera);
    design.eye.pan([4000., 0.]);
    let part = Rect::around([r.min, Point::new(r.min.x + 2_000_000, r.min.y + 1_000_000)]);
    design.eye.reveal(part);
    let p = [r.min.x as f64 + 1e6, r.min.y as f64 + 5e5, design.eye.faces[0]];
    let p = design.eye.camera.to_pixel(p, SIZE).unwrap();
    assert!((p[0] - 500.).hypot(p[1] - 350.) < 1., "{p:?}");
    // The same when it was told so out of sight, where it had next to no size.
    let close = design.eye.camera;
    design.eye.fit();
    design.eye.next([4, SIZE[1]], 1.);
    design.eye.reveal(part);
    design.eye.next(SIZE, 1.);
    assert!((design.eye.camera.scale / close.scale - 1.).abs() < 1e-9 && design.eye.camera.centre == close.centre);
    // Layers pulled apart still fit, for as long as nobody has moved the view.
    design.eye.fit();
    design.look_at(Look3d {
        spread: 1.,
        still: true,
        ..design.look.clone()
    });
    let (low, high) = (
        design.eye.volume.min[2] - design.eye.reach,
        design.eye.volume.max[2] + design.eye.reach,
    );
    assert!(high - low > 0.7 * (r.max.x - r.min.x) as f64);
    (design.eye.volume.min[2], design.eye.volume.max[2]) = (low, high);
    assert!(all_seen(&design.eye));
}

#[test]
fn the_cube_shows_the_sides_that_face_the_viewer() {
    let area = Bounds::new(point(px(0.), px(0.)), size(px(106.), px(106.)));
    let volume = drawing().eye.volume;
    let sides = |face| -> Vec<Face> {
        let c = Camera::fit(&volume, face, SIZE, 10., LENS);
        let list = cube(&c, area);
        // The middle of the picture is on the side that was asked for.
        let over = list.iter().find(|s| inside(&s.edge, area.center())).map(|s| s.face);
        assert!(face == Face::Corner || over == Some(face), "{face:?} {over:?}");
        assert!(list.iter().all(|s| !s.name.is_empty()));
        list.iter().map(|s| s.face).collect()
    };
    for (face, _) in FACES {
        assert_eq!(sides(face), [face]);
    }
    assert_eq!(sides(Face::Corner), [Face::Top, Face::Front, Face::Left]);
}

#[gpui::test]
fn the_board_goes_into_3d_and_turns_with_the_pointer(cx: &mut TestAppContext) {
    let (view, cx) = crate::workspace::tests::open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        assert!(!this.applies_here(&crate::commands::COMMANDS[crate::commands::index("see-top").unwrap()]));
        this.run("d3", window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!(
            (this.board_3d.shown, this.board_3d.pane, this.active_drawing()),
            (true, 1, DrawingId::Solid)
        );
        let r = this.frame.panes[1];
        this.sliding.drawn.panes[1] = r;
        this.update_board_3d(cx, |s| {
            let made = drawing().eye;
            (s.eye.volume, s.eye.faces) = (made.volume, made.faces);
            s.eye.still = true;
            s.arrive(None);
            s.eye.next([r.w as u32, r.h as u32], 1.);
            s.eye.fit();
        });
    });
    let angles = |this: &Workspace, cx: &App| this.board_3d.canvas.read(cx).drawer().eye.camera.angles();
    let was = view.read_with(cx, angles);
    let r = view.read_with(cx, |this, _| this.sliding.drawn.panes[1]);
    let from = point(px(r.x + r.w / 2.), px(r.y + r.h / 2.));
    let to = from + point(px(r.h / 8.), px(-r.h / 16.));
    let none = Modifiers::default();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    let now = view.read_with(cx, angles);
    // An eighth of the height is an eighth of a turn, and the board follows the pointer.
    assert!((now[0] - was[0] + PI / 4.).abs() < 0.02, "{was:?} {now:?}");
    assert!((now[1] - was[1] - PI / 8.).abs() < 0.02, "{was:?} {now:?}");

    // Turning it over does the same to the flat drawing, which it lies down on later.
    view.update_in(cx, |this, window, cx| {
        this.run("flip", window, cx);
        assert!(this.board_shows.flipped && this.board_3d.canvas.read(cx).drawer().eye.below());
        assert!(this.eye_of(DrawingId::Board, cx).unwrap().goal().flipped);
        this.run("flip", window, cx);
        assert!(!this.board_shows.flipped);
    });
    // The cut takes the side nearer to the viewer, which is the front here.
    view.update_in(cx, |this, window, cx| {
        this.run("see-iso", window, cx);
        this.cut_board_3d(0.25, true, cx);
        let o = this.design.scene.outline;
        let at = this.board_3d.options.at.unwrap();
        assert_eq!(at.axis, Axis::Y);
        assert!((at.at - (o.max.y - (o.max.y - o.min.y) / 4)).abs() < 1000);
        this.cut_board_3d(0., true, cx);
        assert!(this.board_3d.options.at.is_none());
        this.run("vtwin", window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert_eq!((this.board_3d.shown, this.board_3d.pane), (true, 0));
        assert_eq!(
            [this.drawing_in_pane(0), this.drawing_in_pane(1)],
            [DrawingId::Solid, DrawingId::Board]
        );
        this.run("d2", window, cx);
        this.run("vsplit", window, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(!this.board_3d.shown && this.drawing_in_pane(0) == DrawingId::Sheet)
    });
}

#[test]
fn a_board_is_cut_out_of_its_ground() {
    // Nothing there, something solid, and half of it clear: 50 % light is written as 188.
    assert_eq!(cut_out(&[0, 0, 0, 255], &[255, 255, 255, 255]), [0; 4]);
    assert_eq!(cut_out(&[12, 90, 200, 255], &[12, 90, 200, 255]), [12, 90, 200, 255]);
    let [r, g, b, a] = cut_out(&[188, 0, 0, 255], &[255, 188, 188, 255]);
    assert!(
        r > 253 && [g, b] == [0, 0] && (127..=129).contains(&a),
        "{r} {g} {b} {a}"
    );
}
