use ecad_model::*;
use i_overlay::i_float::int::point::IntPoint;

use super::{
    body::{Body, Ring},
    holes::Hole,
};

fn square(from: i32, to: i32) -> Ring {
    [[from, from], [to, from], [to, to], [from, to]]
        .map(|[x, y]| IntPoint::new(x, y))
        .to_vec()
}

fn area(face: &(Vec<[f32; 2]>, Vec<u32>)) -> f32 {
    let one = |t: &[u32; 3]| {
        let p = t.map(|i| face.0[i as usize]);
        let (u, v) = (
            [p[1][0] - p[0][0], p[1][1] - p[0][1]],
            [p[2][0] - p[0][0], p[2][1] - p[0][1]],
        );
        (u[0] * v[1] - u[1] * v[0]).abs() / 2.0
    };
    face.1.as_chunks::<3>().0.iter().map(one).sum()
}

#[test]
fn the_body_has_its_cut_outs_and_half_holes() {
    const M: i32 = MM as i32;
    let hole = |x: i32, plating: f32| Hole {
        a: [x, 5 * M],
        b: [x, 5 * M],
        r: MM as f32,
        plating,
        ..Default::default()
    };
    let rings = vec![square(0, 10 * M), square(2 * M, 4 * M)];
    // One hole on the edge and one well inside, which is left to the shader.
    let Body { face, walls } = Body::new(&rings, &[hole(0, 1.0), hole(7 * M, 1.0)]);
    let want = 100.0 - 4.0 - std::f32::consts::PI / 2.0;
    assert!((area(&face) - want).abs() < 0.01, "{}", area(&face));
    let plated: f32 = walls
        .chunks(6)
        .filter(|w| w[0].plated > 0.0)
        .map(|w| (w[1].at[0] - w[0].at[0]).hypot(w[1].at[1] - w[0].at[1]))
        .sum();
    assert!((plated - std::f32::consts::PI).abs() < 0.01, "{plated}");
    // Walls look out of the board: away from its middle on the outside, into the cut-out within.
    for w in walls.chunks(6).filter(|w| w[0].plated == 0.0) {
        let at = [(w[0].at[0] + w[1].at[0]) / 2.0, (w[0].at[1] + w[1].at[1]) / 2.0];
        let next = [at[0] + w[0].normal[0] * 0.01, at[1] + w[0].normal[1] * 0.01];
        let in_board =
            |p: [f32; 2]| p.iter().all(|v| (0.0..=10.0).contains(v)) && !p.iter().all(|v| (2.0..=4.0).contains(v));
        assert!(!in_board(next), "{at:?} {:?}", w[0].normal);
    }
}
