//! Heat from the body of a part to the board under it.

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{K, cooled, heat, heated, say, setup};

/// W/m²K across air under a body that stands 0.1 mm off, on 0.06 mm of solder: conduction and radiation at 60 °C.
const GAP: f64 = 0.0285 / 0.16e-3 + 6.9;

/// A strip of board 10 mm wide with a part's body on it, and a pad under the body. The laminate is so thin that both
/// foils have one temperature, as the formulas assume.
fn strip(long: f64, body: [f64; 2], pad: f64) -> Board {
    let mut b = board(2, 35.0, 0.02);
    edge(&mut b, slab(0.0, 0.0, long, 10.0));
    for l in [F, LayerId(1)] {
        copper(&mut b, A, l, vec![slab(0.0, 0.0, long, 10.0)]);
    }
    let [x0, x1] = body;
    let pad = smd("1", Point::mm((x0 + x1) / 2.0, 5.0), PadShape::Rect, pad, pad, A, F);
    let x = part("X", Point::ZERO, vec![pad]);
    let x = with_body(&b, x, "Made up", slab(x0, 0.0, x1, 10.0));
    add(&mut b, x);
    b
}

fn part_with(mut s: Setup, ohms: f64, off: f64) -> Setup {
    s.parts[0].junction_to_board = Some(ohms);
    s.parts[0].stand_off_mm = Some(off);
    s
}

/// All heat crosses the gap into a strip that carries it along: two fins, one under the body and one beyond it.
#[test]
fn a_body_over_a_gap_on_a_strip() {
    let b = strip(120.0, [0.0, 20.0], 0.1);
    let mut s = part_with(heated(cooled(0.0), 0.2), 1e9, 0.1);
    s.air.film = Some([0.0, 10.0]);
    let h = heat(&b, &s);

    let (w, t, under) = (10e-3, 0.09e-3, 20e-3);
    let carry = (K * 70e-6 + 0.81 * 0.02e-3) * w;
    // The faces of the edge have half the film of the underside.
    let shed = 10.0 * (w + t);
    let long = 120e-3 + 5.0 * t * w / shed;
    let (m1, m2) = (((GAP * w + shed) / carry).sqrt(), (shed / carry).sqrt());
    // For a body one kelvin warm: level + a cosh(m1 x) under it, and c cosh(m2 (long - x)) beyond.
    let level = GAP * w / (GAP * w + shed);
    let beyond = m2 * (m2 * (long - under)).tanh();
    let a = -level * beyond / (m1 * (m1 * under).sinh() + beyond * (m1 * under).cosh());
    let crosses = GAP * w * ((1.0 - level) * under - a * (m1 * under).sinh() / m1);
    let body = h.parts[0].top.unwrap() - 20.0;
    assert!(say("body over a gap on a strip, K", body, 0.2 / crosses, h.error) < 5e-3);
}

/// Take the resistance of the thin gap away, and the body is a pad of its size.
#[test]
fn a_body_close_to_the_board_is_a_pad() {
    let mut s = heated(cooled(0.0), 0.5);
    s.air.film = Some([0.0, 10.0]);
    let mut b = strip(60.0, [20.0, 30.0], 0.1);
    let body = heat(&b, &part_with(s.clone(), 1e9, 0.0)).parts[0].top.unwrap() - 20.0;
    std::sync::Arc::make_mut(&mut b.footprints).clear();
    let pad = smd("1", Point::mm(25.0, 5.0), PadShape::Rect, 10.0, 10.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let pad = heat(&b, &s).parts[0].board - 20.0;
    // Even on the board, the body has the thickness of its solder under it.
    let left = 0.5 / ((0.0285 / 0.06e-3 + 6.9) * 100e-6);
    assert!(say("body with no gap, K", body - left, pad, 0.0) < 0.02);
}

/// With the body far off the board and nothing to cool it, its heat goes through its pads as it did before bodies
/// were known. Radiation is all that still crosses.
#[test]
fn a_body_far_off_the_board_changes_nothing() {
    let b = strip(60.0, [20.0, 25.0], 2.0);
    let mut s = part_with(heated(cooled(0.0), 1.0), 20.0, 1e6);
    s.air.film = Some([0.0, 10.0]);
    let far = heat(&b, &s).parts[0].clone();
    let mut b = b;
    let mut bare = (*b.footprints[0]).clone();
    bare.shapes.clear();
    std::sync::Arc::make_mut(&mut b.footprints).clear();
    add(&mut b, bare);
    let before = heat(&b, &s).parts[0].clone();
    assert_eq!(before.top, None);
    for (far, before) in [
        (far.junction.unwrap(), before.junction.unwrap()),
        (far.board, before.board),
    ] {
        assert!(((far - 20.0) / (before - 20.0) - 1.0).abs() < 5e-3, "{far} {before}");
    }
}

/// In open air, heat leaves by the body too, and all of it is found again.
#[test]
fn a_body_sheds_its_share() {
    let mut s = heated(setup(), 0.5);
    let whole = heat(&strip(60.0, [20.0, 25.0], 2.0), &s);
    assert!(
        (whole.out.iter().sum::<f64>() - 0.5).abs() < 5e-6 && whole.out[3] > 0.0,
        "{:?}",
        whole.out
    );
    // A taller one sheds more, and all else stays cooler.
    s.parts[0].height_mm = Some(5.0);
    let tall = heat(&strip(60.0, [20.0, 25.0], 2.0), &s);
    assert!(tall.out[3] > whole.out[3] && tall.parts[0].top < whole.parts[0].top);
}

/// However the work is shared out between the threads.
#[test]
fn the_same_board_gives_the_same_answer_every_time() {
    let mut b = board(2, 35.0, 1.5);
    edge(&mut b, slab(0.0, 0.0, 40.0, 40.0));
    let pad = smd("1", Point::mm(20.0, 20.0), PadShape::Rect, 0.5, 0.5, A, F);
    let x = part("X", Point::ZERO, vec![pad]);
    let x = with_body(&b, x, "Made up", slab(15.0, 15.0, 25.0, 25.0));
    add(&mut b, x);
    let s = heated(setup(), 1.0);
    let first = heat(&b, &s).parts[0].board;
    for _ in 0..12 {
        assert_eq!(heat(&b, &s).parts[0].board, first);
    }
}
