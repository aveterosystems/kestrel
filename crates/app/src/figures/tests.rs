//! What has to hold for every drawing, whatever the values are.

use gpui::TestAppContext;

use super::{
    Figure, Inks, LIMITS_WIDE, LimitLengths, Shape, limits,
    outline::{Step, is_whole},
    paint::BOX,
};
use crate::{
    checks::Kind,
    drawings::shows::OtherLayers,
    example,
    outlines::{AREA_CORNERS, EDGE_SHAPES, HOLE_KINDS},
    routing::{CLEARANCES, CORNERS, MODES, STYLES, THROUGH, TUNED},
    settings_window::WIDE,
    workspace::tests::open,
};

const MM: i64 = 1_000_000;
/// From nothing to far more than a drawing has room for.
const LENGTHS: [i64; 6] = [0, MM / 20, MM / 5, MM, 5 * MM, 400 * MM];

fn inks(cx: &mut TestAppContext) -> Inks {
    let (view, cx) = open(example::design(), cx);
    view.read_with(cx, |this, _| this.inks())
}

/// All of it can be drawn: no figure is missing, and every size is one.
fn assert_sound(figure: &Figure, what: &str) {
    assert!(!figure.shapes.is_empty(), "{what} is empty");
    for shape in &figure.shapes {
        match shape {
            Shape::Line { steps, .. } | Shape::Area { steps, .. } => {
                assert!(matches!(steps.first(), Some(Step::Move(..))), "{what}: {steps:?}");
                assert!(steps.iter().all(|step| step.is_finite()), "{what}: {steps:?}");
            }
            Shape::Block { from, size, .. } => {
                assert!(from.0.is_finite() && from.1.is_finite(), "{what}: {from:?}");
                assert!(size.0 > 0. && size.1 > 0., "{what}: {size:?}");
            }
            Shape::Words { at: (x, y), .. } => {
                assert!(
                    (0. ..=figure.field.0).contains(x) && (0. ..=figure.field.1).contains(y),
                    "{what}: {x} {y}"
                );
            }
        }
    }
}

/// No box lies on another, so that each can be clicked.
fn assert_boxes_apart(figure: &Figure, wide: f32, what: &str) {
    let places = figure.places_of_boxes(wide);
    for (n, (one, a)) in places.iter().enumerate() {
        for (other, b) in &places[n + 1..] {
            let apart = (a.0 - b.0).abs() >= BOX.0 || (a.1 - b.1).abs() >= BOX.1;
            assert!(apart, "{what}: {one} {a:?} is on {other} {b:?}");
        }
    }
}

#[test]
fn a_path_with_a_slip_in_it_is_noticed() {
    assert!(is_whole("M0 0h5v5z"));
    assert!(!is_whole("M0 0h5vz") && !is_whole("M0 NaN") && !is_whole("M0 0X5"));
}

#[gpui::test]
fn every_choice_can_be_drawn(cx: &mut TestAppContext) {
    let inks = inks(cx);
    for (one, name) in MODES {
        assert_sound(&super::at_obstacle(&inks, one), name);
    }
    for (one, name) in CORNERS {
        assert_sound(&super::track_corner(&inks, one), name);
    }
    for (one, name) in THROUGH {
        assert_sound(&super::via_kind(&inks, one), name);
    }
    for (one, name) in STYLES {
        assert_sound(&super::tuning_bends(&inks, one), name);
    }
    for (one, name) in TUNED {
        assert_sound(&super::tuned_pair(&inks, one), name);
    }
    for (one, name) in CLEARANCES {
        for last_leg in [true, false] {
            assert_sound(&super::clearance(&inks, one, 0.5, last_leg), name);
        }
    }
    for (one, name) in AREA_CORNERS {
        assert_sound(&super::new_shapes(&inks, one, true), name);
        assert_sound(&super::wires(&inks, one), name);
    }
    for (one, name) in EDGE_SHAPES {
        assert_sound(&super::board_outline(&inks, one), name);
    }
    for (one, name, _) in OtherLayers::ALL {
        assert_sound(&super::layers(&inks, one, 0.5, 0.5), name);
    }
}

#[gpui::test]
fn every_check_has_a_mark(cx: &mut TestAppContext) {
    let inks = inks(cx);
    let board = ecad_check::drc::Kind::ALL.iter().map(|kind| Kind::Board(*kind));
    let schematic = ecad_check::erc::Kind::ALL.iter().map(|kind| Kind::Schematic(*kind));
    for kind in board.chain(schematic) {
        assert_sound(&super::check_mark(&inks, super::mark_of(kind)), kind.title());
    }
}

#[gpui::test]
fn lengths_of_any_size_stay_on_the_drawing(cx: &mut TestAppContext) {
    let inks = inks(cx);
    for length in LENGTHS {
        let what = format!("{length} nm");
        for (kind, name) in HOLE_KINDS {
            assert_sound(
                &super::mounting_hole(&inks, length, kind, "3.2"),
                &format!("{name} {what}"),
            );
        }
        assert_sound(&super::board_grid(&inks, length, "1"), &what);
        assert_sound(&super::symbol_grid(&inks, length), &what);
        assert_sound(&super::wire_gap(&inks, Some(length), "1"), &what);
        assert_sound(&super::layer_change(&inks, length), &what);
        for other in LENGTHS {
            let figure = super::test_points(&inks, length, other);
            assert_sound(&figure, &what);
            assert_boxes_apart(&figure, WIDE, &what);
        }
    }
    for share in [0., 0.01, 1.] {
        assert_sound(&super::crosstalk(&inks, share), "crosstalk");
        assert_sound(&super::rise_time(&inks, share * 1e-9), "rise time");
    }
}

#[gpui::test]
fn the_boxes_of_the_limits_keep_clear_of_each_other(cx: &mut TestAppContext) {
    let inks = inks(cx);
    for one in LENGTHS {
        for other in LENGTHS {
            let of = LimitLengths {
                clearance: one,
                track: other,
                via: one,
                ring: other,
                hole: one,
                hole_to_hole: other,
                hole_to_copper: one,
                edge: other,
            };
            let (figure, what) = (limits(&inks, &of), format!("{of:?}"));
            assert_sound(&figure, &what);
            assert_eq!(figure.boxes.len(), ecad_model::Limit::ALL.len());
            assert_boxes_apart(&figure, LIMITS_WIDE, &what);
        }
    }
}
