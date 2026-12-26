//! What every result takes for granted and leaves out, in words.

use super::Study;
use crate::setup::{Setup, Standing};

pub(super) fn assumptions(setup: &Setup, study: Study) -> Vec<String> {
    let mut out = Vec::new();
    let (c, air, lam) = (&setup.copper, &setup.air, &setup.laminate);
    let given: Vec<&str> = c.thickness_um.keys().map(String::as_str).collect();
    out.push(match given.as_slice() {
        [] => "Copper and laminate thickness from the stackup.".into(),
        names => format!("Thickness from the stackup, except copper on {}.", names.join(", ")),
    });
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
            Standing::Upright => "stands upright",
        };
        let moving = if air.speed > 0.0 {
            format!("moving at {} m/s along the board", air.speed)
        } else {
            "still".into()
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
    }
    out
}

pub(super) fn left_out(setup: &Setup, study: Study) -> Vec<String> {
    let mut out = vec!["The error estimate covers the mesh only, not these assumptions.".to_string()];
    if study != Study::Heat {
        out.push("DC only. No switching, ripple or start-up.".into());
        out.push("Tracks at drawn width. Etched tracks are slightly narrower.".into());
    }
    if study != Study::Power {
        out.push("Enclosures, heatsinks, nearby boards and heat through cables aren't included.".into());
        out.push("Parts don't block air or radiate unless they have a junction-to-case value.".into());
        if setup.air.film.is_none() {
            out.push("Cooling is even across each face, so a single hot spot on a cool board can read high.".into());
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
