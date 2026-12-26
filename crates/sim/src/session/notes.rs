//! What every result takes for granted and leaves out, in words.

use super::Study;
use crate::setup::{OuterCopper, Setup, Standing, WindFrom};
use crate::stack::OuterLayer;

pub(super) fn assumptions(setup: &Setup, outer: &[OuterLayer], study: Study) -> Vec<String> {
    let mut out = Vec::new();
    let (c, air, lam) = (&setup.copper, &setup.air, &setup.laminate);
    let given: Vec<&str> = c.thickness_um.keys().map(String::as_str).collect();
    out.push(match given.as_slice() {
        [] => "Copper and laminate thickness come from the board's stackup.".into(),
        names => format!(
            "Thickness comes from the board's stackup, except the copper on {}.",
            names.join(", ")
        ),
    });
    if outer.iter().any(|l| l.unsure) {
        out.push(
            "The outer copper in the stackup counts as finished. If it is the foil before plating, there is more \
             copper, and the board loses less and stays cooler."
                .into(),
        );
    } else if c.outer == Some(OuterCopper::Foil) {
        out.push(format!(
            "The outer copper in the stackup is the foil, with {} µm of plating on top.",
            c.plating_um
        ));
    }
    out.push(format!(
        "Holes are plated with {} µm of copper outside the drill size, and vias are not filled.",
        c.plating_um
    ));
    if let Some(v) = c.unset_hole_mm {
        out.push(format!(
            "Vias without a real hole size in the file are taken as {v} mm."
        ));
    }
    if study != Study::Heat {
        out.push(format!(
            "Copper has {:.4e} Ωm at 20 °C and gains {:.3} % per kelvin.",
            c.resistivity,
            c.per_kelvin * 100.0
        ));
        out.push(match study {
            Study::Both => "The copper's resistance follows its own temperature.".into(),
            _ => format!(
                "All copper is at {} °C. Run power and heat together to include its own warming.",
                air.ambient_c
            ),
        });
        out.push("Surface pads are soldered over their whole area, and holes with pins are full of solder.".into());
        let even: Vec<&str> = setup
            .loads
            .iter()
            .filter(|l| l.pin_ohms.is_none())
            .map(|l| &*l.name)
            .collect();
        if !even.is_empty() {
            out.push(format!("Every pin carries the same current in {}.", even.join(", ")));
        }
        let open: Vec<&str> = setup
            .sources
            .iter()
            .filter(|s| s.to.is_none())
            .map(|s| &*s.name)
            .collect();
        if !open.is_empty() {
            out.push(format!("The return path to {} is perfect.", open.join(", ")));
        }
    }
    if study != Study::Power {
        let way = match air.board {
            Standing::Flat => "lies flat",
            Standing::Upright => "stands upright as it is drawn",
        };
        let moving = match air.wind_from {
            _ if air.speed <= 0.0 => "is still".into(),
            None => format!("moves at {} m/s along it", air.speed),
            Some(from) => format!("comes from the {} at {} m/s", side(from), air.speed),
        };
        out.push(match air.film {
            None => format!(
                "The board {way} with both faces open. The air is at {} °C and {moving}.",
                air.ambient_c
            ),
            Some([t, b]) => format!(
                "The air is at {} °C and takes {t} W/m²K from the top and {b} W/m²K from the bottom.",
                air.ambient_c
            ),
        });
        out.push(format!(
            "Everything around the board is at the air's temperature, and its faces have an emissivity of {}.",
            air.emissivity
        ));
        out.push(format!(
            "The laminate conducts {} W/mK through the board and {} W/mK along it.",
            lam.through, lam.along
        ));
        out.push("Each part's heat enters evenly over its pads.".into());
        if !setup.cables.is_empty() {
            out.push(
                "Each cable is one wire at each pin, long, straight and level in still air. It starts at the pads, \
                 without the connector between."
                    .into(),
            );
        }
    }
    out
}

fn side(from: WindFrom) -> &'static str {
    match from {
        WindFrom::Left => "left",
        WindFrom::Right => "right",
        WindFrom::Top => "top",
        WindFrom::Bottom => "bottom",
    }
}

/// The boards on which our temperatures were held against measurements: the areas of one face in square metres,
/// the most copper layers, the largest rise in kelvin and the fastest air in metres per second.
const MEASURED_M2: std::ops::RangeInclusive<f64> = 0.008..=0.053;
const MEASURED_LAYERS: usize = 8;
const MEASURED_RISE: f64 = 115.0;
const MEASURED_SPEED: f64 = 4.0;

/// What of a question has never been held against a measurement, in words.
pub(super) fn unmeasured(setup: &Setup, face_m2: f64, layers: usize, hottest: f64) -> Option<String> {
    let air = &setup.air;
    let rise = hottest - air.ambient_c;
    let small = face_m2 < *MEASURED_M2.start();
    let what: Vec<&str> = [
        (
            air.speed > 0.0 && air.wind_from.is_none(),
            "air from a side that is not known",
        ),
        (air.speed > MEASURED_SPEED, "air this fast"),
        (small, "a board this small"),
        (!small && !MEASURED_M2.contains(&face_m2), "a board this large"),
        (layers > MEASURED_LAYERS, "a board with this many layers"),
        (rise > MEASURED_RISE, "a board this hot"),
        (!setup.cables.is_empty(), "a cable of a known size"),
    ]
    .into_iter()
    .filter(|w| w.0)
    .map(|w| w.1)
    .collect();
    (!what.is_empty()).then(|| format!("We have not checked {} against a measurement.", what.join(" or ")))
}

pub(super) fn left_out(setup: &Setup, study: Study) -> Vec<String> {
    let mut out = vec!["The estimated error is that of the mesh alone, not of the assumptions.".to_string()];
    if study != Study::Heat {
        out.push("Only steady current is worked out: no switching, ripple or start-up.".into());
        out.push("Tracks are as wide as drawn. Etching makes real ones slightly narrower.".into());
    }
    if study != Study::Power {
        let cabled: Vec<&str> = setup.cables.iter().map(|c| &*c.part).collect();
        out.push(if cabled.is_empty() {
            "Enclosures, heatsinks, neighbouring boards and heat that leaves by cables are not included.".into()
        } else {
            format!(
                "Enclosures, heatsinks, neighbouring boards and cables other than at {} are not included.",
                cabled.join(", ")
            )
        });
        out.push("Parts do not block the air or radiate, unless they have a junction-to-case figure.".into());
        if setup.air.film.is_none() {
            out.push("Still air cools a face as it does a plate as large as the warm part.".into());
            if setup.air.speed > 0.0 {
                out.push(
                    match setup.air.wind_from {
                        None => "Every part gets fresh air. Say where the air comes from, and what one part warms reaches the next.",
                        Some(_) => "High parts stir the air behind them, but do not hold it off what lies there.",
                    }
                    .into(),
                );
            }
        }
        let heated = |part: &str| setup.parts.iter().any(|p| p.part == part);
        let mut cold: Vec<&str> = Vec::new();
        if study == Study::Both {
            let ends = setup
                .loads
                .iter()
                .map(|l| &l.from)
                .chain(setup.sources.iter().map(|s| &s.from));
            cold.extend(ends.map(|p| &*p.part).filter(|p| !heated(p)));
            cold.sort_unstable();
            cold.dedup();
        }
        if !cold.is_empty() {
            out.push(format!(
                "No heat is set for {}, so only the copper around them warms them.",
                cold.join(", ")
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_never_measured_is_told_in_one_sentence() {
        let setup = Setup::default();
        let warm = setup.air.ambient_c + 20.0;
        assert_eq!(unmeasured(&setup, 0.02, 4, warm), None);
        assert_eq!(
            unmeasured(&setup, 0.001, 4, setup.air.ambient_c + 130.0).unwrap(),
            "We have not checked a board this small or a board this hot against a measurement."
        );
        assert!(unmeasured(&setup, 0.1, 4, warm).unwrap().contains("a board this large"));
        assert!(unmeasured(&setup, 0.02, 10, warm).unwrap().contains("this many layers"));
        let mut windy = setup.clone();
        windy.air.speed = 1.0;
        assert!(unmeasured(&windy, 0.02, 4, warm).unwrap().contains("not known"));
        windy.air.wind_from = Some(WindFrom::Left);
        assert_eq!(unmeasured(&windy, 0.02, 4, warm), None);
        windy.air.speed = 8.0;
        assert!(unmeasured(&windy, 0.02, 4, warm).unwrap().contains("air this fast"));
    }
}
