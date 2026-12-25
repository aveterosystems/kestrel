//! The text of a footprint with its 3D model where it was found, turned if need be.

use std::path::Path;
use std::sync::Arc;

use ecad_kicad::{Error, Tree, number, parse_footprint, quote};
use ecad_model::Model3d;

use super::contents::model_for;
use super::{INSIDE, NewFootprint, SuppliedFootprint, SuppliedModel, plain};
use crate::{plain_layers, turned};

/// The version of the format of a footprint, or zero for one that cannot be read.
pub(super) fn version(text: &[u8]) -> u32 {
    Tree::parse(text.to_vec()).map_or(0, |tree| tree.version())
}

/// The footprint as it would be in the user's own library, with its models still in the zip.
pub(super) fn made(from: &SuppliedFootprint, models: &[SuppliedModel], turn: u8) -> Result<NewFootprint, String> {
    let read = |text| parse_footprint(text, Path::new(&from.name), &plain_layers());
    let wrong = |why: Error| format!("The footprint {} could not be read: {why}", from.name);
    let first = read(from.text.clone()).map_err(wrong)?.footprint;
    let mut used = vec![];
    let mut own: Vec<Model3d> = first.models.clone();
    if own.is_empty()
        && let Some(model) = model_for(models, None, &from.name)
    {
        // Some sites leave it to the user to join the two.
        own.push(unturned(&model.name));
    }
    for one in &mut own {
        if let Some(model) = model_for(models, Some(&one.path), &from.name) {
            one.path = format!("{INSIDE}{}", model.name).into();
            if !used.iter().any(|other: &SuppliedModel| other.name == model.name) {
                used.push(model.clone());
            }
        }
        (one.offset, one.rotate) = turned(one.offset, one.rotate, turn);
    }
    let name = plain(&from.name);
    let text = changed(&from.text, &name, &own).map_err(wrong)?;
    let footprint = read(text.clone().into_bytes()).map_err(wrong)?.footprint;
    Ok(NewFootprint {
        name,
        footprint: Arc::new(footprint),
        text,
        models: used,
    })
}

fn unturned(path: &str) -> Model3d {
    Model3d {
        path: path.into(),
        visible: true,
        opacity: 1.0,
        offset: [0.0; 3],
        scale: [1.0; 3],
        rotate: [0.0; 3],
    }
}

/// The text under another name and with other models, and everything else as it is.
fn changed(text: &[u8], name: &str, models: &[Model3d]) -> Result<String, Error> {
    let old = Tree::parse(text.to_vec())?;
    let mut tree = old.clone();
    let root = old.root();
    if let Some(old_name) = root.arg(0) {
        tree.replace(old_name.id(), &quote(name))?;
    }
    for model in root.all("model") {
        tree.remove(model.id())?;
    }
    for model in models {
        tree.insert(root.id(), None, &model_text(model))?;
    }
    Ok(String::from_utf8_lossy(&tree.to_bytes()).into_owned())
}

fn model_text(model: &Model3d) -> String {
    let three = |name: &str, [x, y, z]: [f64; 3]| format!(" ({name} (xyz {} {} {}))", number(x), number(y), number(z));
    let mut text = format!("(model {}", quote(&model.path));
    if !model.visible {
        text += " (hide yes)";
    }
    if model.opacity != 1.0 {
        text += &format!(" (opacity {})", number(model.opacity));
    }
    text += &three("offset", model.offset);
    text += &three("scale", model.scale);
    text += &three("rotate", model.rotate);
    text + ")"
}

/// The text of a footprint with its models as files in this folder.
pub(crate) fn with_files(text: &str, models: &[SuppliedModel], folder: &Path) -> String {
    models.iter().fold(text.to_owned(), |text, model| {
        let file = folder.join(&model.name).to_string_lossy().replace('\\', "/");
        text.replace(&quote(&format!("{INSIDE}{}", model.name)), &quote(&file))
    })
}
