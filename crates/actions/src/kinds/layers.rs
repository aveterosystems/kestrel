//! How many copper layers the board has, and what it is made of: one of the stackups that board makers sell.

use ecad_edit::{STANDARDS, StackWish, Standard, Uses, layers_that_go, restack, what_is_on};
use ecad_model::{Board, CopperUse, LayerId, LayerKind, Nm};
use serde_json::{Value, json};

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    words::{counted, listed, mm, trimmed},
};

const USUAL_THICKNESS: Nm = 1_600_000;

/// The stackup a board is to have.
#[derive(Clone, Debug)]
pub struct Layers {
    pub standard: &'static Standard,
    pub wish: StackWish,
    pub uses: Uses,
}

pub(crate) const KIND: Kind = Kind {
    name: "set_layers",
    about: "Sets how many copper layers the board has, with a standard stackup of a board maker. Do it before routing.",
    takes: || {
        json!({
            "copper_layers": { "type": "integer", "enum": [2, 4, 6, 8] },
            "thickness_mm": { "type": "number" },
            "outer_copper_um": { "type": "number" },
            "inner_copper_um": { "type": "number" },
            "inner": { "type": "array", "items": { "enum": ["signal", "plane", "mixed"] },
                "description": "From the top" },
            "stackup": { "type": "string", "description": "By name" },
        })
    },
    needs: &["copper_layers"],
    verbs: ("Setting", "Set", "Couldn't set"),
    object: "the layers",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let copper_layers = given.given["copper_layers"].as_u64().unwrap_or(0) as usize;
    if !STANDARDS.iter().any(|one| one.copper_layers() == copper_layers) {
        return Err("Standard stackups have 2, 4, 6 or 8 copper layers. Others are made in Board setup.".into());
    }
    let copper = |key: &str| -> Result<Option<Nm>, String> {
        match given.given[key].is_null() {
            true => Ok(None),
            false => given.length(key, 0, 5.0..=210.0).map(|um| Some(um / 1000)),
        }
    };
    // As thick as KiCad takes a board whose file doesn't say.
    let thickness = Some(given.board.thickness)
        .filter(|&is| is > 0)
        .unwrap_or(USUAL_THICKNESS);
    let mut wish = StackWish {
        copper_layers,
        thickness: given.length("thickness_mm", thickness, 0.2..=6.5)?,
        copper: (copper("outer_copper_um")?, copper("inner_copper_um")?),
    };
    let standard = match &given.given["stackup"] {
        Value::Null => Standard::closest(&wish).ok_or_else(|| none_so_thick(&wish))?,
        name => {
            let standard = named(name.as_str().unwrap_or_default(), copper_layers)?;
            if copper_layers > 2 {
                wish.thickness = standard.thickness;
            }
            standard
        }
    };
    let uses = uses(given, copper_layers - 2)?;
    Ok(Action::SetLayers(Layers { standard, wish, uses }))
}

fn of_count(count: usize) -> impl Iterator<Item = &'static Standard> {
    STANDARDS.iter().filter(move |one| one.copper_layers() == count)
}

fn none_so_thick(wish: &StackWish) -> String {
    let mut all: Vec<Nm> = of_count(wish.copper_layers).map(|one| one.thickness).collect();
    all.sort_unstable();
    all.dedup();
    let layers = counted(wish.copper_layers, "copper layer");
    let (asked, there) = (mm(wish.thickness), listed(all.into_iter().map(mm), 8));
    format!("No standard stackup with {layers} is about {asked} thick. thickness_mm can be: {there}.")
}

fn named(name: &str, count: usize) -> Result<&'static Standard, String> {
    let found = of_count(count).find(|one| one.name.eq_ignore_ascii_case(name));
    found.ok_or_else(|| {
        let all = listed(of_count(count).map(|one| one.name), 8);
        let layers = counted(count, "copper layer");
        format!("No standard stackup with {layers} is called {name}. There are: {all}.")
    })
}

fn uses(given: &Given, count: usize) -> Result<Uses, String> {
    let names = given.names("inner")?;
    if given.given["inner"].is_null() {
        return Ok(None);
    }
    if names.len() != count {
        return Err(format!("inner needs a use for each inner layer, {count} here."));
    }
    let one = |name: &str| match name {
        "signal" => Ok(CopperUse::Signal),
        "plane" => Ok(CopperUse::Power),
        "mixed" => Ok(CopperUse::Mixed),
        _ => Err(format!("inner takes signal, plane or mixed, and not {name}.")),
    };
    names.into_iter().map(one).collect::<Result<_, _>>().map(Some)
}

pub(crate) fn run(layers: &Layers, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let Layers { standard, wish, uses } = layers;
    let gone = layers_that_go(board, wish.copper_layers);
    let on = what_is_on(board, &gone);
    if !on.is_empty() {
        let names = listed(gone.iter().map(|layer| name(board, *layer)), 8);
        return Err(format!(
            "{names} would go, with {}. Move or remove what is on them first.",
            on.join(" and ")
        ));
    }
    let plan = restack(board, standard, wish, uses).map_err(|why| why.to_string())?;
    if plan.is_of(board) {
        return Err(format!("The board has the stackup {} already.", standard.name));
    }
    let thickness = plan.sheets.iter().map(|sheet| sheet.0.thickness).sum();
    let planes = plan
        .copper
        .iter()
        .filter(|copper| copper.0.kind == LayerKind::Copper(CopperUse::Power));
    let planes: Vec<_> = planes.map(|copper| copper.0.name.to_string()).collect();
    let said = said(layers, thickness, &planes);
    Ok(Done {
        relayered: Some(plan),
        said,
        left: others(standard).into_iter().collect(),
        ..Done::default()
    })
}

fn name(board: &Board, layer: LayerId) -> &str {
    &board.layers[usize::from(layer.0)].name
}

/// What was taken, and what is worth knowing of it.
fn said(layers: &Layers, thickness: Nm, planes: &[String]) -> String {
    let Layers { standard, wish, .. } = layers;
    let (outer, inner) = (
        wish.copper.0.unwrap_or(standard.copper.0),
        wish.copper.1.unwrap_or(standard.copper.1),
    );
    let um = |length: Nm| format!("{} µm", trimmed(length as f64 / 1000.0, 1));
    let count = standard.copper_layers();
    let mut said = format!("{count} copper layers, {} thick. ", mm(thickness / 10_000 * 10_000));
    if count == 2 {
        said += &format!("Copper {}.", um(outer));
        return said;
    }
    said += &format!(
        "Stackup {} from {}: {} from outer to next layer, copper {} outside and {} inside.",
        standard.name,
        standard.maker,
        mm(gap(standard)),
        um(outer),
        um(inner)
    );
    if (outer, inner) != standard.copper {
        said += " The maker's own has other copper, so ask for this one.";
    }
    match planes {
        [] => {}
        [one] => said += &format!(" Plane: {one}."),
        _ => said += &format!(" Planes: {}.", listed(planes, 8)),
    }
    said
}

/// The other stackups with as many layers.
fn others(standard: &Standard) -> Option<String> {
    let count = standard.copper_layers();
    let others = of_count(count).filter(|one| one.name != standard.name);
    let others = others.map(|one| format!("{} ({}, {})", one.name, mm(one.thickness), mm(gap(one))));
    let others: Vec<String> = others.collect();
    let head = "Other stackups, with thickness and gap from outer to next layer";
    (!others.is_empty()).then(|| format!("{head}: {}", listed(others, 8)))
}

/// From an outer layer to the next, which decides the width of a track for an impedance.
fn gap(standard: &Standard) -> Nm {
    standard.insulation().next().map_or(0, |sheet| sheet.thickness)
}
