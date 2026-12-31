//! The roughness of copper as the project's own file has it: Rz of its upper and lower face in micrometres, by the name of the layer.
//! KiCad's stackup has no word for it.

use ecad_edit::roughness_fits;
use ecad_model::{Nm, Roughness, StackKind, StackLayer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Where it is in the file.
pub(super) const KEY: &str = "copper_roughness";

#[derive(Serialize, Deserialize)]
struct Faces {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    upper_rz_um: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lower_rz_um: Option<f64>,
}

/// Puts what the file says into the copper of the stack. `Err` has what to tell the user of what couldn't be read, and
/// that copper is then taken as smooth.
pub(super) fn read_into(stack: &mut [StackLayer], value: Option<&Value>) -> Result<(), String> {
    let Some(layers) = value.and_then(Value::as_object) else {
        return Ok(());
    };
    let mut wrong = Vec::new();
    for (name, faces) in layers {
        let sheet = stack.iter_mut().find(|s| is_copper(s) && *s.name == **name);
        // A face without a figure isn't known, and one with a figure that can't be is wrong.
        let face = |typed: Option<f64>| typed.map_or(Some(None), |v| rz(v).map(Some));
        let read = Faces::deserialize(faces)
            .ok()
            .and_then(|f| Some((face(f.upper_rz_um)?, face(f.lower_rz_um)?)));
        match (sheet, read) {
            (Some(sheet), Some((upper, lower))) => sheet.roughness = Roughness { upper, lower },
            _ => wrong.push(name.as_str()),
        }
    }
    match wrong.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "Couldn't read the copper roughness of {}, so it's taken as smooth.",
            wrong.join(", ")
        )),
    }
}

/// What the file holds for the stack. `None` when no copper has a figure.
pub(super) fn value(stack: &[StackLayer]) -> Result<Option<Value>, String> {
    let micrometres = |rz: Option<Nm>| rz.map(|rz| rz as f64 / 1e3);
    let mut layers = Map::new();
    for sheet in stack
        .iter()
        .filter(|s| is_copper(s) && s.roughness != Roughness::default())
    {
        let faces = Faces {
            upper_rz_um: micrometres(sheet.roughness.upper),
            lower_rz_um: micrometres(sheet.roughness.lower),
        };
        layers.insert(
            sheet.name.to_string(),
            serde_json::to_value(faces).map_err(|e| e.to_string())?,
        );
    }
    Ok((!layers.is_empty()).then_some(Value::Object(layers)))
}

fn is_copper(sheet: &StackLayer) -> bool {
    matches!(sheet.kind, StackKind::Copper(_))
}

/// Nanometres from micrometres, if copper can be that rough.
fn rz(micrometres: f64) -> Option<Nm> {
    let rz = (micrometres * 1e3).round() as Nm;
    (micrometres.is_finite() && roughness_fits(rz).is_ok()).then_some(rz)
}
