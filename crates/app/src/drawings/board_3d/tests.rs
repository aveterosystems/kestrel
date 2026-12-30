use std::{collections::BTreeSet, f64::consts::PI, time::Instant};

use ecad_model::{LayerId, LayerSet, Point, Rect, Side};
use ecad_render::{
    Camera as Flat2, LayerMode,
    three::{Axis, Camera, Cut, Face, LENS, Library, Scene as Scene3, Volume},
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
            names::{Named, names_in_view},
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
fn it_starts_over_the_flat_drawing_and_goes_back_to_it() {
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
        assert!((tilt - if flipped { PI } else { 0. }).abs() < 1e-6, "{tilt}");

        d.leave(Some(flat));
        assert!(matches!(d.stage, Stage::Going));
        settle(&mut d.eye);
        let back = d.eye.camera.flat(d.eye.faces[usize::from(flipped)]);
        assert!((back.scale / flat.scale - 1.).abs() < 1e-6 && back.flipped == flipped);
        assert!((0..2).all(|i| (back.centre[i] - flat.centre[i]).abs() < 10.));
    }
    // Something by itself is seen from a corner.
    let mut d = drawing();
    d.is_alone = true;
    d.arrive(None);
    assert!((0.5..PI - 0.5).contains(&d.eye.camera.angles()[1]));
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

/// A part on the example's board, from its middle in shares of the board and its sizes in nanometres.
fn named(eye: &Eye3d, name: &str, side: Side, at: [f64; 2], wide: [f64; 2], tall: f64) -> Named {
    let volume = &eye.volume;
    let middle = [0, 1].map(|i| volume.min[i] + (volume.max[i] - volume.min[i]) * at[i]);
    let face = eye.faces[usize::from(side == Side::Bottom)];
    let heights = if side == Side::Top {
        [face, face + tall]
    } else {
        [face - tall, face]
    };
    Named {
        name: name.into(),
        uuid: name.into(),
        side,
        placed: true,
        room: Volume {
            min: [middle[0] - wide[0] / 2., middle[1] - wide[1] / 2., heights[0]],
            max: [middle[0] + wide[0] / 2., middle[1] + wide[1] / 2., heights[1]],
        },
        printed: None,
    }
}

#[test]
fn names_float_over_the_parts_that_can_be_seen() {
    let mut d = drawing();
    let look_at = |d: &mut Board3dDraw, face| d.eye.camera = Camera::fit(&d.eye.volume, face, SIZE, 40., 0.);
    let long = d.eye.volume.max[0] - d.eye.volume.min[0];
    let (large, small) = (long / 8., long / 200.);
    let part = |name, side, at, wide: f64| named(&d.eye, name, side, at, [wide; 2], 1e6);
    let mut names = [
        part("U1", Side::Top, [0.3, 0.3], large),
        part("U2", Side::Top, [0.7, 0.7], large),
        // Over the first one.
        part("U3", Side::Top, [0.301, 0.3], large * 0.9),
        part("U4", Side::Bottom, [0.3, 0.7], large),
        part("R1", Side::Top, [0.5, 0.5], small),
    ];
    let none = BTreeSet::new();
    let shown = |d: &Board3dDraw, names: &[Named], unnamed: &BTreeSet<_>| {
        let list = names_in_view(names, unnamed, &d.look, &d.eye);
        list.iter().map(|n| n.name.to_string()).collect::<Vec<_>>()
    };
    look_at(&mut d, Face::Top);
    assert_eq!(shown(&d, &names, &none), ["U1", "U2"]);
    let first = &names_in_view(&names, &none, &d.look, &d.eye)[0];
    let over = [names[0].room.min, names[0].room.max].map(|p| d.eye.camera.to_pixel(p, SIZE).unwrap()[0]);
    assert!(
        (first.middle[0] - (over[0] + over[1]) / 2.).abs() < 0.01,
        "{first:?} {over:?}"
    );
    assert_eq!(shown(&d, &names, &BTreeSet::from(["U2".into()])), ["U1"]);
    look_at(&mut d, Face::Bottom);
    assert_eq!(shown(&d, &names, &none), ["U4"]);

    look_at(&mut d, Face::Top);
    // A name that can be read in print is not written again, unless the printing is hidden.
    names[0].printed = Some((LayerId(5), 3e6));
    d.look.visible.insert(LayerId(5));
    assert_eq!(shown(&d, &names[..2], &none), ["U2"]);
    d.look.visible = LayerSet::default();
    assert_eq!(shown(&d, &names[..2], &none), ["U1", "U2"]);

    // The part that is cut away takes its name with it.
    let middle = (d.eye.volume.min[0] + d.eye.volume.max[0]) / 2.;
    d.look.cut = Some(Cut {
        axis: Axis::X,
        at: middle as i64,
    });
    let left = d.eye.camera.nearer(Axis::X) > 0.;
    assert_eq!(shown(&d, &names[..2], &none), [if left { "U1" } else { "U2" }]);
    d.look.cut = None;

    // With the layers apart it goes up with its part, and comes nearer to the viewer.
    look_at(&mut d, Face::Front);
    d.eye.camera.look(0., 0.8, d.eye.camera.centre);
    let height = |d: &Board3dDraw| names_in_view(&names[..1], &none, &d.look, &d.eye)[0].middle[1];
    let before = height(&d);
    d.eye.reach = 5e6;
    let by = 5e6 * d.eye.camera.scale * 0.8_f64.sin();
    assert!((before - height(&d) - by).abs() < 0.01, "{before} {by}");
    d.look.mode = LayerMode::Only;
    assert!(shown(&d, &names, &none).is_empty());
}

#[test]
fn a_name_behind_a_tall_part_is_left_out() {
    let mut d = drawing();
    d.eye.camera = Camera::fit(&d.eye.volume, Face::Corner, SIZE, 40., LENS);
    let long = d.eye.volume.max[0] - d.eye.volume.min[0];
    let wide = [long / 8.; 2];
    // y points down, so the one further down is nearer to the viewer.
    let behind = named(&d.eye, "U1", Side::Top, [0.5, 0.35], wide, 1e6);
    let mut before = named(&d.eye, "J1", Side::Top, [0.5, 0.35], wide, long / 3.);
    let nearer = d.eye.camera.axes()[2];
    for i in 0..2 {
        let by = nearer[i].signum() * long / 8.;
        (before.room.min[i], before.room.max[i]) = (before.room.min[i] + by, before.room.max[i] + by);
    }
    let shown = |d: &Board3dDraw, names: &[Named]| names_in_view(names, &BTreeSet::new(), &d.look, &d.eye).len();
    let mut both = [behind, before];
    assert_eq!(shown(&d, &both), 1);
    // Names can be read through a part that isn't placed, and one that isn't shown.
    both[1].placed = false;
    assert_eq!(shown(&d, &both), 2);
    both[1].placed = true;
    d.look.parts = false;
    assert_eq!(shown(&d, &both), 2);
}
