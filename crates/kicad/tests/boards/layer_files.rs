//! Which of the files that KiCad exports belongs to which layer.

use std::path::{Path, PathBuf};

use ecad_model::*;

use crate::common::files;

/// The name KiCad gives a layer in a file name.
pub fn in_file_name(layer: &Layer) -> String {
    let name = layer.title.as_deref().unwrap_or(&layer.name);
    let name = match name {
        "Dwgs.User" => "User_Drawings",
        "Cmts.User" => "User_Comments",
        "Eco1.User" => "User_Eco1",
        "Eco2.User" => "User_Eco2",
        other => other,
    };
    name.replace("Adhes", "Adhesive")
        .replace("SilkS", "Silkscreen")
        .replace("CrtYd", "Courtyard")
        .replace(['.', ' ', '/'], "_")
}

/// The file for a layer, such as `a-F_Fab.gbr`.
pub fn layer_file(folder: &Path, layer: &Layer) -> Option<PathBuf> {
    // Old boards that name a layer after itself keep that name.
    let names = [in_file_name(layer), layer.name.replace('.', "_")];
    let is = |f: &str| names.iter().any(|n| f.starts_with(&format!("a-{n}.")));
    files(&[folder.to_owned()], is).pop()
}
