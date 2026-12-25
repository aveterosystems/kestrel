//! Against full 3D solutions by finite elements, which share no code and no method with this one. The
//! scripts are in `tests/return_path`.

use super::patterns::Size;
use super::tests::{AROUND, ONE, PAIR, space, stack};
use super::*;

/// Reflected and lost at 1, 3, 10 and 20 GHz, by `three_d.py ideal`.
type InThreeD = [(f64, f64); 4];

#[test]
fn power_lost_is_that_of_a_3d_solver() {
    let (apart, middle): (&[(f64, f64)], _) = (&[(-1.0, 0.0), (1.0, 0.0)], ONE);
    let cases: [(Planes, &[f64], InThreeD); 8] = [
        (
            space(0.5, ONE, &[]),
            &[1.0],
            [(0.0433, 0.0298), (0.0970, 0.0828), (0.1991, 0.2118), (0.2628, 0.3049)],
        ),
        (
            space(0.5, ONE, &AROUND[..1]),
            &[1.0],
            [(0.0217, 0.0040), (0.0609, 0.0181), (0.1743, 0.1024), (0.2726, 0.2341)],
        ),
        (
            space(0.5, ONE, &AROUND[..2]),
            &[1.0],
            [(0.0142, 0.0008), (0.0421, 0.0036), (0.1378, 0.0264), (0.2680, 0.1067)],
        ),
        (
            space(0.5, ONE, AROUND),
            &[1.0],
            [(0.0102, 0.0001), (0.0307, 0.0004), (0.1025, 0.0023), (0.2081, 0.0094)],
        ),
        (
            space(0.5, PAIR, &[]),
            &[1.0, -1.0],
            [(0.0096, 0.0001), (0.0290, 0.0005), (0.1000, 0.0148), (0.1926, 0.0884)],
        ),
        (
            space(0.5, PAIR, &[(0.0, 1.5)]),
            &[1.0, -1.0],
            [(0.0101, 0.0004), (0.0294, 0.0016), (0.0926, 0.0117), (0.1774, 0.0401)],
        ),
        (
            space(0.5, apart, &[]),
            &[1.0, 0.0],
            [(0.0513, 0.0289), (0.1092, 0.0755), (0.2160, 0.1829), (0.2890, 0.2961)],
        ),
        (
            space(0.5, apart, middle),
            &[1.0, 0.0],
            [(0.0225, 0.0041), (0.0625, 0.0179), (0.1765, 0.0984), (0.2759, 0.2333)],
        ),
    ];
    for (i, (space, drive, wanted)) in cases.iter().enumerate() {
        for (hertz, (reflected, lost)) in [1e9, 3e9, 10e9, 20e9].into_iter().zip(wanted) {
            let found = Scattering::new(space, hertz, drive, &Store::default()).unwrap();
            let into = drive.iter().map(|d| d * d).sum::<f64>();
            let back = found.waves[..drive.len()].iter().map(|w| w.norm_sqr()).sum::<f64>();
            assert!(
                ((back / into).sqrt() - reflected).abs() < 0.0005,
                "case {i} at {hertz}: {reflected}"
            );
            assert!(
                (found.lost() - lost).abs() < 0.001,
                "case {i} at {hertz}: {} for {lost}",
                found.lost()
            );
        }
    }
}

/// Through several planes, against `stack.py` at 3, 10 and 20 GHz: the waves that come out.
#[test]
fn stacks_of_planes_are_those_of_a_3d_solver() {
    use Meets::{Joined as J, Open as O};
    type Waves = &'static [(f64, f64)];
    let right = &[(1.0, 0.0)];
    let mut cases: Vec<(Planes, &[f64], [Waves; 3])> = vec![
        // Two spaces, no ground via.
        (
            stack(&[0.5, 0.3], ONE, &[], &[]),
            &[1.0],
            [
                &[(0.1257, 0.1050), (0.9044, -0.1997)],
                &[(0.2822, 0.0951), (0.6989, -0.3979)],
                &[(0.3580, -0.0349), (0.4757, -0.5347)],
            ],
        ),
        // Two spaces, ground via.
        (
            stack(&[0.5, 0.3], ONE, right, &[J, J, J]),
            &[1.0],
            [
                &[(0.0664, 0.0799), (0.9661, -0.1737)],
                &[(0.2137, 0.1487), (0.7708, -0.4539)],
                &[(0.3669, 0.0347), (0.4680, -0.6109)],
            ],
        ),
        // Past one power plane.
        (
            stack(&[0.4, 0.4], ONE, right, &[J, O, J]),
            &[1.0],
            [
                &[(0.0312, 0.0901), (0.9647, -0.1797)],
                &[(0.1942, 0.1670), (0.7584, -0.4634)],
                &[(0.3556, 0.0470), (0.4472, -0.6125)],
            ],
        ),
        // Past two power planes.
        (
            stack(&[0.2, 0.6, 0.2], ONE, &[(1.0, 0.0), (0.0, -1.5)], &[J, O, O, J]),
            &[1.0],
            [
                &[(0.0283, 0.0980), (0.9654, -0.2089)],
                &[(0.2220, 0.1953), (0.7043, -0.5603)],
                &[(0.4228, 0.0182), (0.2714, -0.6889)],
            ],
        ),
        // Pair past a power plane.
        (
            stack(&[0.4, 0.4], PAIR, &[(0.0, 1.5)], &[J, O, J]),
            &[1.0, -1.0],
            [
                &[
                    (0.0181, 0.0551),
                    (0.0043, -0.0271),
                    (0.9778, -0.1456),
                    (-1.0002, 0.1175),
                ],
                &[
                    (0.1038, 0.1090),
                    (-0.0242, -0.1219),
                    (0.8502, -0.4080),
                    (-0.9299, 0.4209),
                ],
                &[
                    (0.2099, 0.0888),
                    (-0.1917, -0.1812),
                    (0.6017, -0.6662),
                    (-0.6188, 0.7600),
                ],
            ],
        ),
        // Small holes.
        (
            stack(&[0.2, 0.2], ONE, &[(0.8, 0.0)], &[J, O, J]),
            &[1.0],
            [
                &[(0.0144, 0.0610), (0.9845, -0.1063)],
                &[(0.1007, 0.1527), (0.8874, -0.3038)],
                &[(0.2504, 0.1592), (0.7005, -0.4592)],
            ],
        ),
    ];
    cases[0].0.gaps[1].permittivity = 3.6;
    cases[1].0.gaps[1].permittivity = 3.6;
    for barrel in &mut cases[5].0.barrels {
        (barrel.radius, barrel.opening) = (0.12e-3, 0.3e-3);
    }
    let store = Store::default();
    for (i, (planes, drive, wanted)) in cases.iter().enumerate() {
        for (hertz, wanted) in [3e9, 10e9, 20e9].into_iter().zip(wanted) {
            let found = Scattering::new(planes, hertz, drive, &store).unwrap();
            let finer = Scattering::sized(planes, hertz, drive, Size { te: 4, tm: 3, count: 4 }, &store).unwrap();
            let gap = |s: &Scattering| found_gap(s, wanted);
            assert!(
                gap(&finer) < gap(&found),
                "case {i} at {hertz}: more patterns do not come closer"
            );
            assert!(gap(&found) < 0.003, "case {i} at {hertz}: {}", gap(&found));
        }
    }
}

fn found_gap(found: &Scattering, wanted: &[(f64, f64)]) -> f64 {
    let pairs = found.waves.iter().zip(wanted);
    let gaps = pairs.map(|(got, w)| (got - Number::new(w.0, w.1)).norm());
    gaps.fold(0.0, f64::max)
}
