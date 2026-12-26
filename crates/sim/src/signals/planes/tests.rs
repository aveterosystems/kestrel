//! Against the Python twin in `tests/return_path/series.py`, and against laws that any true answer
//! obeys. `tests_3d` holds the comparisons with a 3D solver.

use super::bessel::*;
use super::patterns::Size;
use super::*;
use std::f64::consts::PI;

fn mm(places: &[(f64, f64)]) -> Vec<[f64; 2]> {
    places.iter().map(|&(x, y)| [x * 1e-3, y * 1e-3]).collect()
}

/// Two planes this far apart, with signal vias and ground vias of the same size.
pub fn space(height: f64, signals: &[(f64, f64)], grounds: &[(f64, f64)]) -> Planes {
    stack(&[height], signals, grounds, &[Meets::Joined; 2])
}

pub fn stack(heights: &[f64], signals: &[(f64, f64)], grounds: &[(f64, f64)], joined: &[Meets]) -> Planes {
    let barrel = |at, meets| Barrel {
        at,
        radius: 0.15e-3,
        opening: 0.45e-3,
        meets,
    };
    let open = vec![Meets::Open; heights.len() + 1];
    let through = mm(signals).into_iter().map(|at| barrel(at, open.clone()));
    let grounds = mm(grounds).into_iter().map(|at| barrel(at, joined.to_vec()));
    let gap = |h: &f64| Gap {
        height: h * 1e-3,
        permittivity: 4.2,
    };
    Planes {
        gaps: heights.iter().map(gap).collect(),
        signals: signals.len(),
        barrels: through.chain(grounds).collect(),
        end: None,
    }
}

/// With coaxial lines at both ends, as on paper.
pub fn on_paper(planes: &Planes, hertz: f64, drive: &[f64], size: Size) -> Option<Scattering> {
    let ohms = planes.coaxial();
    Scattering::sized(planes, hertz.into(), &Lines { drive, ohms }, size, &Store::default())
}

pub const FAR_MORE: Size = Size {
    te: 4,
    tm: 3,
    count: 4,
    every_wave: true,
};
const EVERY_WAVE: Size = Size {
    every_wave: true,
    ..Size::USED
};

pub const ONE: &[(f64, f64)] = &[(0.0, 0.0)];
pub const PAIR: &[(f64, f64)] = &[(0.0, -0.5), (0.0, 0.5)];
pub const AROUND: &[(f64, f64)] = &[(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];

fn close(got: Number, wanted: (f64, f64), within: f64) {
    let wanted = Number::new(wanted.0, wanted.1);
    assert!(
        (got - wanted).norm() <= within * wanted.norm().max(1e-3),
        "{got} instead of {wanted}"
    );
}

#[test]
fn bessel_functions_are_those_of_scipy() {
    let z = |re, im| Number::new(re, im);
    let fine = 1e-12;
    close(growing(0, z(0.0, 0.3)), (0.9776262465382961, 0.0), fine);
    close(leaving(0, z(0.0, 0.3)), (1.2680623707339136, -1.5356517170406374), fine);
    close(growing_slope(-1, z(0.0, 0.3)), (0.48323019229461606, 0.0), fine);
    close(
        leaving_slope(1, z(0.0, 0.3)),
        (10.7386080570501, 0.7590562110527743),
        fine,
    );
    close(leaving(3, z(2.0, 0.0)), (0.6473853909486342, 0.0), fine);
    close(leaving_slope(-3, z(2.0, 0.0)), (-1.2248378409890073, 0.0), fine);
    close(growing(2, z(55.0, 0.0)), (3.99930233726775e22, 0.0), fine);
    close(growing_scaled(2, z(2000.0, 0.0)), (0.008912259328736726, 0.0), fine);
    close(leaving_scaled(2, z(2000.0, 0.0)), (0.02805123522454489, 0.0), fine);
    let four = Standing::new(4, 12.0);
    let wanted = [
        (four.j, 0.18249896464415108),
        (four.y, -0.15121770441750623),
        (four.j_slope, 0.13430395131637562),
        (four.y_slope, 0.1794120451525804),
        (Standing::new(0, 0.5).j_slope, -0.2422684576748739),
        (Standing::new(0, 0.5).y_slope, 1.4714723926702433),
    ];
    wanted
        .iter()
        .for_each(|&(got, wanted)| close(got.into(), (wanted, 0.0), fine));
}

#[test]
fn waves_are_those_of_the_python_twin() {
    let uneven = &[(0.0, 1.5), (-0.8, -1.1)];
    type Case<'a> = (Planes, f64, &'a [f64], &'a [(f64, f64)]);
    let cases: [Case; 5] = [
        (
            space(0.5, ONE, &[]),
            3e9,
            &[1.0],
            &[(0.0552713073, 0.0798128828), (0.9432154635, -0.134805324)],
        ),
        (
            space(0.5, ONE, &AROUND[..1]),
            20e9,
            &[1.0],
            &[(0.2486654482, 0.1123240896), (0.6844972974, -0.4717782457)],
        ),
        (
            space(1.0, PAIR, &[]),
            20e9,
            &[1.0, -1.0],
            &[
                (0.3234688277, 0.1142862132),
                (-0.3234688277, -0.1142862132),
                (0.4485822377, -0.7498467157),
                (-0.4485822377, 0.7498467157),
            ],
        ),
        (
            space(1.0, PAIR, uneven),
            3e9,
            &[1.0, -1.0],
            &[
                (0.0091323118, 0.0529066138),
                (-0.006979746, -0.0496725059),
                (0.9856819748, -0.1546146831),
                (-0.9878344689, 0.1513813142),
            ],
        ),
        (
            space(1.0, PAIR, uneven),
            20e9,
            &[1.0, -1.0],
            &[
                (0.2674197227, 0.1438343279),
                (-0.2761518475, -0.1603453681),
                (0.5036773668, -0.7805517233),
                (-0.4949410723, 0.7970681854),
            ],
        ),
    ];
    for (space, hertz, drive, wanted) in cases {
        for (size, within) in [(EVERY_WAVE, 2e-9), (Size::USED, 2e-6)] {
            let found = on_paper(&space, hertz, drive, size).unwrap();
            assert_eq!(found.waves.len(), wanted.len());
            for (got, wanted) in found.waves.iter().zip(wanted) {
                assert!(
                    (got - Number::new(wanted.0, wanted.1)).norm() < within,
                    "{got} instead of {wanted:?}"
                );
            }
        }
    }
}

#[test]
fn laws_hold() {
    let uneven = space(0.5, &[(0.0, 0.0), (1.3, 0.4)], &[(-0.8, 0.9), (0.6, -1.1), (2.4, 1.0)]);
    for hertz in [1e9, 20e9] {
        let currents = uneven.admittance(hertz.into(), EVERY_WAVE, &Store::default()).unwrap();
        for i in 0..4 {
            for j in 0..i {
                let gap = (currents[(i, j)] - currents[(j, i)]).norm();
                assert!(gap < 1e-11 * currents[(i, i)].norm(), "reciprocity: {gap}");
            }
        }
        for drive in [[1.0, 0.0], [1.0, 1.0], [1.0, -1.0], [0.3, -1.0]] {
            assert!(
                on_paper(&uneven, hertz, &drive, EVERY_WAVE).unwrap().lost() > -1e-12,
                "power from nothing"
            );
        }
    }
    let turn = |i: i32| f64::from(i) / 24.0 * 2.0 * PI;
    let ring: Vec<(f64, f64)> = (0..24).map(|i| (turn(i).cos(), turn(i).sin())).collect();
    let mut closed = space(0.5, ONE, &ring);
    closed.barrels[1..].iter_mut().for_each(|b| b.radius = 0.1e-3);
    assert!(
        on_paper(&closed, 10e9, &[1.0], EVERY_WAVE).unwrap().lost().abs() < 1e-11,
        "a closed ring leaks"
    );
}

#[test]
fn more_patterns_change_little() {
    for layout in [space(0.5, ONE, &AROUND[..1]), space(0.5, PAIR, &[])] {
        let drive = &[1.0, -1.0][..layout.signals];
        let used = on_paper(&layout, 10e9, drive, Size::USED).unwrap();
        let finer = on_paper(&layout, 10e9, drive, FAR_MORE).unwrap();
        let gaps = used.waves.iter().zip(&finer.waves).map(|(a, b)| (a - b).norm());
        assert!(gaps.fold(0.0, f64::max) < 3e-4);
    }
}

#[test]
fn what_cannot_be_worked_out_is_refused() {
    let mut shut = space(0.5, ONE, &[]);
    shut.barrels[0].opening = shut.barrels[0].radius;
    assert!(on_paper(&shut, 1e9, &[1.0], Size::USED).is_none());
    let same_place = space(0.5, ONE, ONE);
    assert!(on_paper(&same_place, 1e9, &[1.0], Size::USED).is_none());
    assert!(on_paper(&space(0.5, ONE, &[]), 0.0, &[1.0], Size::USED).is_none());
}

#[test]
fn an_end_of_the_planes_is_a_mirror() {
    let grounds = [(0.4, 1.2), (-0.7, -0.9)];
    // It runs through (1, 0.5), and each place is as far before it as its image is behind it.
    let end = End {
        at: [1e-3, 0.5e-3],
        angle: 2.0,
    };
    let mut before = space(0.5, ONE, &grounds);
    let mut both = space(0.5, &[(0.0, 0.0), (0.0, 0.0)], &[grounds, grounds].concat());
    before.end = Some(end);
    for behind in [1, 4, 5] {
        both.barrels[behind].at = end.image(both.barrels[behind].at);
    }
    for hertz in [1e9, 20e9] {
        let one = on_paper(&before, hertz, &[1.0], EVERY_WAVE).unwrap();
        let two = on_paper(&both, hertz, &[1.0, 1.0], EVERY_WAVE).unwrap();
        for (i, wave) in one.waves.iter().enumerate() {
            assert!(
                (wave - two.waves[2 * i]).norm() < 1e-11,
                "{wave} for {}",
                two.waves[2 * i]
            );
        }
        let without = on_paper(&space(0.5, ONE, &grounds), hertz, &[1.0], EVERY_WAVE).unwrap();
        assert!((one.lost() / without.lost() - 1.0).abs() > 0.05);
    }
}
