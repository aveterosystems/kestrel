//! Cables: the end of a strip against the closed formula for a fin, and a wire warmed by its own current against its
//! equation solved step by step.

use std::f64::consts::PI;

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{K, RHO, cooled, heat, heated, rise, say, setup};

/// How much wider strands are than a solid wire of the same copper.
const STRANDED: f64 = 1.15;

/// A strip 10 mm wide with copper on both faces, warmed by X at one end and with J at the other, on both faces as well.
fn strip(long: f64) -> Board {
    let mut b = board(2, 35.0, 0.4);
    edge(&mut b, slab(0.0, 0.0, long, 10.0));
    for l in [F, LayerId(1)] {
        copper(&mut b, A, l, vec![slab(0.0, 0.0, long, 10.0)]);
    }
    let end = |x| smd("1", Point::mm(x, 5.0), PadShape::Rect, 4.0, 10.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![end(2.0)]));
    let both = Pad {
        layers: [F, LayerId(1)].into_iter().collect(),
        ..end(long - 2.0)
    };
    add(&mut b, part("J", Point::ZERO, vec![both]));
    b
}

fn cabled(mut s: Setup, mm2: f64, bare: bool, amps: f64) -> Setup {
    s.cables.push(Cable {
        part: "J".into(),
        mm2,
        bare,
        amps: Some(amps),
        ..Default::default()
    });
    s
}

/// What goes in comes out, with the cable as one of the ways.
fn balanced(h: &Heat) {
    let cables: f64 = h.cables.iter().map(|c| c.watts).sum();
    assert!((h.out[4] - cables).abs() < 1e-12, "{} {cables}", h.out[4]);
    let out: f64 = h.out.iter().sum();
    assert!((out / h.from_parts - 1.0).abs() < 1e-5, "{out} {}", h.from_parts);
}

/// A strip that is heated evenly over one end and tied by G to a temperature at the other, with a film along it.
#[test]
fn strip_with_a_cable_at_its_end() {
    let (film, watts) = (10.0, 0.5);
    let (w, t, a) = (10e-3, 0.47e-3, 4e-3);
    let carry = (K * 70e-6 + 0.81 * t) * w;
    let shed = film * 2.0 * (w + t);
    let m = (shed / carry).sqrt();
    // A tip that cools acts like a fin longer by half its thickness.
    let (heater, free) = (a + t / 2.0, 116e-3 + t / 2.0);
    for (mm2, amps) in [(4.0, 0.0), (25.0, 0.0), (4.0, 12.0)] {
        let area = mm2 * 1e-6;
        let around = PI * STRANDED * (4.0 * area / PI).sqrt();
        let made = amps * amps * RHO / area;
        let net = film * around - 0.00393 * made;
        let (takes, far) = ((net * K * area).sqrt(), made / net);
        let h = heat(&strip(120.0), &cabled(heated(cooled(film), watts), mm2, true, amps));
        balanced(&h);
        // Under the cable's pad the copper has one temperature, and still loses heat to the air.
        let end = (takes + shed * (a + t / 2.0)) / (carry * m);
        let all = carry * m * ((m * free).sinh() + end * (m * free).cosh());
        let exact = |x: f64| {
            let left = m * (free - x);
            let warmed = watts / heater * (m * heater).sinh() / m * (left.cosh() + end * left.sinh());
            (warmed + takes * far * (m * x).cosh()) / all
        };
        let name = format!("{mm2} mm², {amps} A");
        for x in [20.0, 60.0, 112.0] {
            let there = exact(x * 1e-3 + t / 2.0);
            assert!(
                say(
                    &format!("strip at {x} mm with {name}, K"),
                    rise(&h, x, 5.0),
                    there,
                    h.error
                ) < 5e-3
            );
        }
        let watts = takes * (exact(free) - far);
        assert!(say(&format!("into the cable, {name}, W"), h.cables[0].watts, watts, h.error) < 0.01);
        assert!((h.cables[0].far - 20.0 - far).abs() < 1e-6);
    }
}

/// Watts that a metre of H07V-K sheds at a rise above air of 20 °C. Written apart from the solver: air from Incropera
/// and DeWitt, table A.4, the film by their 9.34, and Stefan and Boltzmann.
fn shed(rise: f64, bare: f64, across: f64) -> f64 {
    const AIR: [[f64; 3]; 5] = [
        [250.0, 11.44, 22.3],
        [300.0, 15.89, 26.3],
        [350.0, 20.92, 30.0],
        [400.0, 26.41, 33.8],
        [450.0, 32.39, 37.3],
    ];
    let through = (across / bare).ln() / (2.0 * PI * 0.16);
    let outside = |surface: f64| {
        let kelvin = 293.15 + surface / 2.0;
        let i = AIR.iter().rposition(|row| row[0] <= kelvin).unwrap().min(3);
        let part = (kelvin - AIR[i][0]) / 50.0;
        let at = |column: usize| AIR[i][column] + part * (AIR[i + 1][column] - AIR[i][column]);
        let (viscosity, conduct) = (at(1) * 1e-6, at(2) * 1e-3);
        let rayleigh = 9.81 / kelvin * surface * across.powi(3) * 0.71 / viscosity.powi(2);
        let spread = (1.0 + (0.559f64 / 0.71).powf(0.5625)).powf(8.0 / 27.0);
        let nusselt = (0.6 + 0.387 * rayleigh.powf(1.0 / 6.0) / spread).powi(2);
        let radiated = 0.9 * 5.670374e-8 * ((293.15 + surface).powi(4) - 293.15f64.powi(4));
        PI * across * (nusselt * conduct / across * surface + radiated)
    };
    // What the surface sheds has to come through the insulation.
    let (mut low, mut high) = (0.0, rise);
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if outside(middle) * through > rise - middle {
            high = middle;
        } else {
            low = middle;
        }
    }
    outside(low)
}

/// The wire's equation, k A T'' = shed - made, in steps from far away to the board.
#[test]
fn a_wire_that_warms_itself() {
    // Sizes and diameters over the insulation from the data sheet of Kabelwerk Eupen, within 4 % of ours.
    // The last board is so long that its far end hardly feels the part, so the wire warms it.
    for (mm2, wall, amps, watts, long) in [
        (2.5, 0.8, 24.0, 2.0, 20.0),
        (2.5, 0.8, 0.0, 2.0, 20.0),
        (25.0, 1.2, 80.0, 2.0, 20.0),
        (0.5, 0.6, 9.0, 0.3, 20.0),
        (2.5, 0.8, 24.0, 0.1, 120.0),
    ] {
        let area = mm2 * 1e-6;
        let bare = STRANDED * (4.0 * area / PI).sqrt();
        let across = bare + 2e-3 * wall;
        let balance = |rise: f64| shed(rise.max(0.0), bare, across) - amps * amps * RHO / area * (1.0 + 0.00393 * rise);
        let h = heat(&strip(long), &cabled(heated(setup(), watts), mm2, false, amps));
        balanced(&h);

        let (mut low, mut far) = (0.0, 300.0);
        for _ in 0..60 {
            let middle = (low + far) / 2.0;
            if balance(middle) > 0.0 {
                far = middle
            } else {
                low = middle
            }
        }
        if amps > 0.0 {
            let name = format!("{mm2} mm² by its own {amps} A, K");
            assert!(say(&name, h.cables[0].far - 20.0, far, 0.0) < 0.01);
        } else {
            far = 0.0;
        }

        let end = h.cables[0].end - 20.0;
        let way = (end - far).signum();
        // Near its far temperature the rise grows by a fixed share with each metre.
        let nudge = 1e-3 * way;
        let slope = |rise: f64| balance(rise) / (K * area);
        let grows = (slope(far + nudge) / nudge).sqrt();
        let (mut rise, mut steep) = (far + nudge, grows * nudge);
        let step = 1e-3 / grows;
        while (end - rise) * way > 0.0 {
            let half = [rise + steep * step / 2.0, steep + slope(rise) * step / 2.0];
            rise += half[1] * step;
            steep += slope(half[0]) * step;
        }
        let name = format!("into {mm2} mm² with {amps} A, W");
        assert!(say(&name, h.cables[0].watts, K * area * steep, h.error) < 0.01);
    }
}
