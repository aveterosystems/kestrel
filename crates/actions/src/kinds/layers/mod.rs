//! How many copper layers the board has, and what it is made of: one of the stackups that board makers sell. `limits`
//! holds what copper on it has to keep to, which goes by the maker as well.

mod limits;

use ecad_edit::{Command, MakerLimits, STANDARDS, StackWish, Standard, Uses, layers_that_go, restack, what_is_on};
use ecad_model::{Board, CopperUse, LayerId, LayerKind, Nm};
use limits::Wanted;
use serde_json::{Value, json};

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    words::{counted, listed, mm, trimmed},
};

const USUAL_THICKNESS: Nm = 1_600_000;

/// An ounce of copper, as makers call it.
const USUAL_COPPER: Nm = 35_000;

/// What can be asked of the layers besides their number.
const OF_STACKUP: [&str; 5] = ["thickness_mm", "outer_copper_um", "inner_copper_um", "inner", "stackup"];

/// What a board is to be made of.
#[derive(Clone, Debug)]
pub struct Layers {
    /// `None` leaves the layers as they are.
    pub stackup: Option<Stackup>,
    pub limits: Wanted,
}

/// The stackup a board is to have.
#[derive(Clone, Debug)]
pub struct Stackup {
    pub standard: &'static Standard,
    pub wish: StackWish,
    pub uses: Uses,
}

pub(crate) const KIND: Kind = Kind {
    name: "set_layers",
    about: "Sets how many copper layers the board has, with a board maker's standard stackup and limits. Do it before routing.",
    takes: || {
        let mut takes = json!({
            "copper_layers": { "type": "integer", "enum": [2, 4, 6, 8] },
            "thickness_mm": { "type": "number" },
            "outer_copper_um": { "type": "number" },
            "inner_copper_um": { "type": "number" },
            "inner": { "type": "array", "items": { "enum": ["signal", "plane", "mixed"] },
                "description": "From the top" },
            "stackup": { "type": "string", "description": "By name" },
        });
        for (key, value) in limits::takes() {
            takes[key] = value;
        }
        takes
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
    let limits = limits::read(given)?;
    let has_it = given.board.copper().count() == copper_layers && !given.board.stackup.is_empty();
    let is_as_it_was = OF_STACKUP.iter().all(|&key| given.given[key].is_null());
    if has_it && !limits.is_empty() && is_as_it_was {
        return Ok(Action::SetLayers(Layers { stackup: None, limits }));
    }
    let maker = limits.maker.and_then(|name| {
        STANDARDS
            .iter()
            .map(|one| one.maker)
            .find(|maker| name.starts_with(maker))
    });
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
        Value::Null => Standard::closest(&wish, maker).ok_or_else(|| none_so_thick(&wish))?,
        name => {
            let standard = named(name.as_str().unwrap_or_default(), copper_layers)?;
            if copper_layers > 2 {
                wish.thickness = standard.thickness;
            }
            standard
        }
    };
    // The two layers there are figures for are those of OSH Park, whose copper is a little thicker than that of others.
    if copper_layers == 2 && maker.is_some_and(|maker| maker != standard.maker) {
        wish.copper.0 = wish.copper.0.or(Some(USUAL_COPPER));
    }
    let uses = uses(given, copper_layers - 2)?;
    let stackup = Some(Stackup { standard, wish, uses });
    Ok(Action::SetLayers(Layers { stackup, limits }))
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
    let Some(stackup) = &layers.stackup else {
        let chosen = layers.limits.on(board, &MakerLimits::for_board(board), None)?;
        return Ok(with_limits(
            chosen.ok_or("The board has these limits already.")?,
            Done::default(),
        ));
    };
    let Stackup { standard, wish, .. } = stackup;
    let (outer, inner) = copper(stackup);
    let thickest = if wish.copper_layers > 2 {
        outer.max(inner)
    } else {
        outer
    };
    let suited = MakerLimits::for_copper(wish.copper_layers, thickest);
    // The one for two layers is taken for any maker.
    let maker = (wish.copper_layers > 2).then_some(standard.maker);
    let chosen = layers.limits.on(board, &suited, maker)?;
    let done = restacked(stackup, board)?;
    match (done, chosen) {
        (None, None) => Err(format!("The board has the stackup {} already.", standard.name)),
        (done, None) => Ok(done.unwrap_or_default()),
        (done, Some(chosen)) => Ok(with_limits(chosen, done.unwrap_or_default())),
    }
}

/// `None` when the board has that stackup already.
fn restacked(stackup: &Stackup, board: &Board) -> Result<Option<Done>, String> {
    let Stackup { standard, wish, uses } = stackup;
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
        return Ok(None);
    }
    let thickness = plan.sheets.iter().map(|sheet| sheet.0.thickness).sum();
    let planes = plan
        .copper
        .iter()
        .filter(|copper| copper.0.kind == LayerKind::Copper(CopperUse::Power));
    let planes: Vec<_> = planes.map(|copper| copper.0.name.to_string()).collect();
    Ok(Some(Done {
        relayered: Some(plan),
        said: said(stackup, thickness, &planes),
        left: others(standard).into_iter().collect(),
        ..Done::default()
    }))
}

fn with_limits(chosen: limits::Chosen, mut done: Done) -> Done {
    done.commands.push(Command::Limits(Box::new(chosen.limits)));
    let said = [done.said, chosen.said];
    done.said = said
        .iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    done.left.extend(chosen.left);
    done
}

/// Of the outer layers and of the inner ones.
fn copper(stackup: &Stackup) -> (Nm, Nm) {
    let Stackup { standard, wish, .. } = stackup;
    (
        wish.copper.0.unwrap_or(standard.copper.0),
        wish.copper.1.unwrap_or(standard.copper.1),
    )
}

fn name(board: &Board, layer: LayerId) -> &str {
    &board.layers[usize::from(layer.0)].name
}

/// What was taken, and what is worth knowing of it.
fn said(stackup: &Stackup, thickness: Nm, planes: &[String]) -> String {
    let standard = stackup.standard;
    let (outer, inner) = copper(stackup);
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
