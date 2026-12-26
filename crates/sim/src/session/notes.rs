//! What every result takes for granted and leaves out, in words.

use super::Study;
use crate::setup::{OuterCopper, Setup, Standing, WindFrom};
use crate::stack::OuterLayer;

pub(super) fn assumptions(setup: &Setup, outer: &[OuterLayer], study: Study) -> Vec<String> {
    let mut out = Vec::new();
    let (c, air, lam) = (&setup.copper, &setup.air, &setup.laminate);
    let given: Vec<&str> = c.thickness_um.keys().map(String::as_str).collect();
    out.push(match given.as_slice() {
        [] => "Copper and laminate thickness from the stackup.".into(),
        names => format!("Thickness from the stackup, except copper on {}.", names.join(", ")),
    });
    if outer.iter().any(|l| l.unsure) {
        out.push(
            "Outer copper in the stackup is assumed finished. If it's the foil before plating, there's more \
                copper and the board runs cooler."
                .into(),
        );
    } else if c.outer == Some(OuterCopper::Foil) {
        out.push(format!(
            "Outer copper in the stackup is foil, plus {} µm of plating.",
            c.plating_um
        ));
    }
    out.push(format!(
        "Plating of {} µm, added outside the drill size. Vias aren't filled.",
        c.plating_um
    ));
    if let Some(v) = c.unset_hole_mm {
        out.push(format!("Vias with no hole size in the file use {v} mm."));
    }
    if study != Study::Heat {
        out.push(format!(
            "Copper resistivity {:.4e} Ωm at 20 °C, rising {:.3} % per kelvin.",
            c.resistivity,
            c.per_kelvin * 100.0
        ));
        out.push(match study {
            Study::Both => "Copper resistance follows the calculated temperature.".into(),
            _ => format!(
                "All copper at {} °C. Run power and heat together to include self-heating.",
                air.ambient_c
            ),
        });
        out.push("Surface pads are fully soldered. Pin holes are filled with solder.".into());
        let even: Vec<&str> = setup
            .loads
            .iter()
            .filter(|l| l.pin_ohms.is_none())
            .map(|l| &*l.name)
            .collect();
        if !even.is_empty() {
            out.push(format!("Equal current per pin in {}.", even.join(", ")));
        }
        let open: Vec<&str> = setup
            .sources
            .iter()
            .filter(|s| s.to.is_none())
            .map(|s| &*s.name)
            .collect();
        if !open.is_empty() {
            out.push(format!("Ideal return path to {}.", open.join(", ")));
        }
    }
    if study != Study::Power {
        let way = match air.board {
            Standing::Flat => "lies flat",
            Standing::Upright => "stands upright as drawn",
        };
        let moving = match air.wind_from {
            _ if air.speed <= 0.0 => "still".into(),
            None => format!("moving at {} m/s along the board", air.speed),
            Some(from) => format!("blowing from the {} at {} m/s", side(from), air.speed),
        };
        out.push(match air.film {
            None => format!(
                "The board {way} with both faces open, in {} °C air, {moving}.",
                air.ambient_c
            ),
            Some([t, b]) => format!(
                "Air at {} °C, cooling {t} W/m²K on top and {b} W/m²K on the bottom.",
                air.ambient_c
            ),
        });
        out.push(format!(
            "Surroundings at air temperature. Surface emissivity {}.",
            air.emissivity
        ));
        out.push(format!(
            "Laminate conductivity {} W/mK through the board, {} W/mK in plane.",
            lam.through, lam.along
        ));
        out.push("Each part's heat is spread evenly over its pads.".into());
        if !setup.readings.is_empty() {
            out.push("Temperatures corrected by the measured ones.".into());
        }
        if !sinks(setup).is_empty() {
            out.push("Heatsinks: aluminium, in the middle of the part, in room air.".into());
            if air.speed > 0.0 && air.film.is_none() {
                out.push(
                    match air.wind_from {
                        None => "Wind blows along the heatsink fins.",
                        Some(_) => "Wind across heatsink fins isn't counted.",
                    }
                    .into(),
                );
            }
        }
        if !setup.cables.is_empty() {
            out.push(
                "Cables: one long, straight, level wire per pin in still air. The connector isn't modelled.".into(),
            );
        }
    }
    out
}

/// The parts whose heatsink counts.
fn sinks(setup: &Setup) -> Vec<&str> {
    let whole = setup.heatsinks.iter().filter(|s| s.is_complete());
    whole.map(|s| &*s.part).collect()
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
        (air.speed > 0.0 && air.wind_from.is_none(), "an unknown wind direction"),
        (air.speed > MEASURED_SPEED, "air this fast"),
        (small, "a board this small"),
        (!small && !MEASURED_M2.contains(&face_m2), "a board this large"),
        (layers > MEASURED_LAYERS, "a board with this many layers"),
        (rise > MEASURED_RISE, "a board this hot"),
        (!setup.cables.is_empty(), "a cable of a known size"),
        (!sinks(setup).is_empty(), "a heatsink on a board"),
    ]
    .into_iter()
    .filter(|w| w.0)
    .map(|w| w.1)
    .collect();
    let (last, rest) = what.split_last()?;
    let what = if rest.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} or {last}", rest.join(", "))
    };
    Some(format!("Not checked against measurements for {what}."))
}

pub(super) fn left_out(setup: &Setup, study: Study) -> Vec<String> {
    let mut out = vec!["The error estimate covers the mesh only, not these assumptions.".to_string()];
    if study != Study::Heat {
        out.push("DC only. No switching, ripple or start-up.".into());
        out.push("Tracks at drawn width. Etched tracks are slightly narrower.".into());
    }
    if study != Study::Power {
        let cabled: Vec<&str> = setup.cables.iter().map(|c| &*c.part).collect();
        let cables = match cabled.as_slice() {
            [] => "heat through cables".into(),
            names => format!("cables other than at {}", names.join(", ")),
        };
        let sinks = match sinks(setup).as_slice() {
            [] => "heatsinks".into(),
            names => format!("heatsinks other than on {}", names.join(", ")),
        };
        out.push(format!(
            "Enclosures, nearby boards, {sinks} and {cables} aren't included."
        ));
        out.push("Parts don't block air or radiate unless they have a junction-to-case value.".into());
        if setup.air.film.is_none() {
            out.push("Still-air cooling is based on the size of the warm area.".into());
            if setup.air.speed > 0.0 {
                out.push(
                    match setup.air.wind_from {
                        None => {
                            "Every part gets unheated air. Set the wind direction to include heating from \
                            upstream parts."
                        }
                        Some(_) => "Tall parts add turbulence but don't shelter what's behind them.",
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
                "No power set for {}. Only nearby copper heats them.",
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
            "Not checked against measurements for a board this small or a board this hot."
        );
        assert!(unmeasured(&setup, 0.1, 4, warm).unwrap().contains("a board this large"));
        assert!(unmeasured(&setup, 0.02, 10, warm).unwrap().contains("this many layers"));
        let mut many = setup.clone();
        many.air.speed = 5.0;
        assert_eq!(
            unmeasured(&many, 0.001, 4, warm).unwrap(),
            "Not checked against measurements for an unknown wind direction, air this fast or a board this small."
        );
        let mut windy = setup.clone();
        windy.air.speed = 1.0;
        assert!(
            unmeasured(&windy, 0.02, 4, warm)
                .unwrap()
                .contains("an unknown wind direction")
        );
        windy.air.wind_from = Some(WindFrom::Left);
        assert_eq!(unmeasured(&windy, 0.02, 4, warm), None);
        windy.air.speed = 8.0;
        assert!(unmeasured(&windy, 0.02, 4, warm).unwrap().contains("air this fast"));
    }
}
