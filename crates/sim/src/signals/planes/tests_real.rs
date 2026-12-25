//! Real vias, with their tracks, pads and air, against full 3D solutions by `tests/return_path/layers.py`.
//! Here the shape on paper is not the shape that was solved, so this says how far a real via is from it.

use super::tests::{ONE, PAIR, stack};
use super::*;
use crate::signals::Lost;
use Meets::{Joined as J, Open as O};

/// Lengths in millimetres.
struct Kind {
    /// Between the planes.
    heights: &'static [f64],
    /// Radius of the barrel, and of its opening.
    barrel: f64,
    opening: f64,
    /// Of the tracks at both ends.
    ohms: f64,
}

const THICK: Kind = Kind {
    heights: &[1.13],
    barrel: 0.17,
    opening: 0.58,
    ohms: 50.0,
};
const THIN: Kind = Kind {
    heights: &[0.2],
    barrel: 0.12,
    opening: 0.3,
    ohms: 50.0,
};
const fn usual(heights: &'static [f64]) -> Kind {
    Kind {
        heights,
        barrel: 0.12,
        opening: 0.35,
        ohms: 50.0,
    }
}

/// The share of the power that is lost at 1, 3 and 10 GHz.
fn lost(kind: &Kind, signals: &[(f64, f64)], ground: Option<(f64, &[Meets])>) -> [f64; 3] {
    lost_beside(None, kind, signals, ground)
}

fn lost_beside(end: Option<End>, kind: &Kind, signals: &[(f64, f64)], ground: Option<(f64, &[Meets])>) -> [f64; 3] {
    let grounds: Vec<(f64, f64)> = ground.iter().map(|&(way, _)| (0.0, way)).collect();
    let mut planes = stack(kind.heights, signals, &grounds, ground.map_or(&[], |g| g.1));
    planes.end = end;
    for barrel in &mut planes.barrels {
        (barrel.radius, barrel.opening) = (kind.barrel * 1e-3, kind.opening * 1e-3);
    }
    let lines = Lines {
        drive: &[1.0, -1.0][..signals.len()],
        ohms: [kind.ohms; 2],
    };
    let store = Store::default();
    [1e9, 3e9, 10e9].map(|hertz| Scattering::new(&planes, hertz.into(), &lines, &store).unwrap().lost())
}

/// Between tracks on the outer layers: within a tenth of the 3D figure, or a quarter of a point.
#[test]
fn what_a_real_via_loses_is_within_a_tenth() {
    let power = usual(&[0.4, 0.4]);
    let many = usual(&[0.2, 0.6, 0.2]);
    type Case<'a> = (&'a Kind, &'a [(f64, f64)], Option<(f64, &'a [Meets])>, [f64; 3]);
    let cases: [Case; 14] = [
        (&THICK, ONE, None, [0.0424, 0.1125, 0.2479]),
        (&THICK, ONE, Some((1.6, &[J, J])), [0.0084, 0.0379, 0.1777]),
        (&THICK, PAIR, None, [0.0001, 0.0009, 0.0208]),
        (&THICK, PAIR, Some((1.5, &[J, J])), [0.0005, 0.0023, 0.0158]),
        (&THIN, ONE, None, [0.0078, 0.0231, 0.0695]),
        (&THIN, ONE, Some((0.8, &[J, J])), [0.0010, 0.0047, 0.0281]),
        (&THIN, ONE, Some((3.0, &[J, J])), [0.0028, 0.0128, 0.0738]),
        (&THIN, PAIR, None, [0.0000, 0.0002, 0.0043]),
        (&power, ONE, None, [0.0305, 0.0844, 0.2170]),
        (&power, ONE, Some((0.8, &[J, O, J])), [0.0038, 0.0170, 0.0954]),
        (&power, ONE, Some((2.0, &[J, O, J])), [0.0082, 0.0364, 0.1867]),
        (&power, PAIR, Some((1.5, &[J, O, J])), [0.0003, 0.0014, 0.0113]),
        (&many, ONE, Some((0.8, &[J, J, J, J])), [0.0047, 0.0208, 0.1124]),
        (&many, ONE, Some((0.8, &[J, O, O, J])), [0.0047, 0.0210, 0.1171]),
    ];
    for (i, (kind, signals, ground, wanted)) in cases.into_iter().enumerate() {
        for (found, wanted) in lost(kind, signals, ground).into_iter().zip(wanted) {
            assert!(
                (found - wanted).abs() <= (wanted / 10.0).max(0.0025),
                "case {i}: {found:.4} for {wanted}"
            );
        }
    }
}

/// Between thin tracks of 98 ohms a fenced via reads low, and the 3D figure is still in the range we state.
#[test]
fn what_a_via_between_thin_tracks_loses_is_in_the_range() {
    let narrow = Kind {
        ohms: 98.0,
        ..usual(&[0.5])
    };
    let cases = [
        (None, [0.0100, 0.0300, 0.0985]),
        (Some((0.8, &[J, J][..])), [0.0013, 0.0061, 0.0411]),
    ];
    for (ground, wanted) in cases {
        for (found, wanted) in lost(&narrow, ONE, ground).into_iter().zip(wanted) {
            let range = Lost::between(found, found);
            assert!(range.least <= wanted && wanted <= range.most, "{range:?} for {wanted}");
        }
    }
}

/// To a track on an inner layer, 0.2 mm above the lowest plane: the 3D figure lies between what crossing
/// one space costs, and crossing both.
#[test]
fn what_a_via_to_an_inner_layer_loses_is_in_the_range() {
    let (one, both) = (usual(&[0.5]), usual(&[0.5, 0.4]));
    type Case<'a> = (&'a [(f64, f64)], Option<f64>, [f64; 3]);
    let cases: [Case; 8] = [
        (ONE, None, [0.0230, 0.0642, 0.1798]),
        (ONE, Some(0.8), [0.0028, 0.0125, 0.0736]),
        (ONE, Some(2.0), [0.0061, 0.0272, 0.1543]),
        (PAIR, Some(1.5), [0.00024, 0.0011, 0.0092]),
        // With a stub down to the lowest layer.
        (ONE, None, [0.0230, 0.0645, 0.1900]),
        (ONE, Some(0.8), [0.0028, 0.0126, 0.0783]),
        // 0.1 mm above the lowest plane, and 0.3 mm.
        (ONE, Some(0.8), [0.0034, 0.0150, 0.0952]),
        (ONE, Some(0.8), [0.0025, 0.0112, 0.0631]),
    ];
    for (signals, ground, wanted) in cases {
        let least = lost(&one, signals, ground.map(|way| (way, &[J, J][..])));
        let most = lost(&both, signals, ground.map(|way| (way, &[J, J, J][..])));
        for (i, wanted) in wanted.into_iter().enumerate() {
            assert!(
                least[i] < wanted && wanted < most[i],
                "{} {wanted} {}",
                least[i],
                most[i]
            );
        }
    }
}

/// Past a single plane the current may not have to cross anything, or cross all.
#[test]
fn what_a_via_past_one_plane_loses_is_in_the_range() {
    let below = usual(&[0.4]);
    let cases = [(None, [0.0039, 0.0114, 0.0374]), (Some(0.8), [0.0005, 0.0023, 0.0149])];
    for (ground, wanted) in cases {
        let most = lost(&below, ONE, ground.map(|way| (way, &[J, J][..])));
        assert!(wanted.iter().zip(most).all(|(wanted, most)| *wanted < most), "{most:?}");
    }
}

/// 3 mm from where the board and its planes stop, with a ground via on the other side or none, and the
/// same without an end. The 3D box is 12 mm to each side with an end, and 16 mm for the first two figures.
#[test]
fn what_a_via_beside_the_edge_loses_is_within_a_tenth() {
    let kind = usual(&[0.5]);
    let end = Some(End {
        at: [0.0, 3e-3],
        angle: 0.0,
    });
    let ground = Some((-1.5, &[J, J][..]));
    let cases = [
        (end, None, [0.0356, 0.0960, 0.1394]),
        (end, ground, [0.0042, 0.0273, 0.1302]),
        (None, None, [0.0193, 0.0550, 0.1494]),
        (None, ground, [0.0041, 0.0187, 0.1044]),
    ];
    for (end, ground, wanted) in cases {
        for (found, wanted) in lost_beside(end, &kind, ONE, ground).into_iter().zip(wanted) {
            assert!((found / wanted - 1.0).abs() < 0.1, "{found:.4} for {wanted}");
        }
    }
}
