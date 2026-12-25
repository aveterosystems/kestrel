//! A board with more or fewer copper layers.
//!
//! KiCad names the inner layers by their place, so with a new one in the middle those below it get other names. Every
//! item that says which layer it is on has to follow, also those that the model has no place for. So this changes the
//! file itself and reads it again.
//!
//! - `mod`: what every layer is called from now on
//! - `items`: everything on the board
//! - `settings`: the table of layers, the stack and the layers to plot
//!
//! The tests are those of `ecad-edit`, which says what layers there can be.

mod items;
mod settings;

use std::{collections::HashMap, path::Path};

use ecad_model::*;

use super::write_board;
use crate::board::from_tree;
use crate::{Error, LoadedBoard, Tree};

/// Reads `edited` as if its file had other copper layers.
///
/// `copper` has the layers from the top down, each with the one it is now, and `sheets` the stack with the place of
/// each sheet in the stack as it is now. What is on a layer that is not among them goes with it. The board that comes
/// back belongs to the file that comes back with it, and to no other. `path` is where the file is, for its project.
pub fn relayer(
    loaded: &LoadedBoard,
    edited: &Board,
    copper: &[(Layer, Option<LayerId>)],
    sheets: &[(StackLayer, Option<usize>)],
    path: &Path,
) -> Result<LoadedBoard, Error> {
    let text = write_board(loaded, edited)?.to_bytes().into_owned();
    let mut tree = Tree::parse(text)?;
    if tree.version() < 20200922 {
        return Err(Error::Edit(
            "the file is from before KiCad 6. Open it in a newer KiCad and save it there first",
        ));
    }
    let old: Vec<&str> = edited
        .copper()
        .map(|l| &*edited.layers[usize::from(l.0)].name)
        .collect();
    let names = Renamed::new(&old, copper);
    let source = tree.clone();
    settings::change(&source, &mut tree, &names, copper, sheets)?;
    tree.edit_all(items::edits(&source, &names)?)?;
    let tree = Tree::parse(tree.to_bytes().into_owned())?;
    Ok(from_tree(tree, path))
}

/// What the copper layers were called and what they are called now.
struct Renamed<'a> {
    /// `None` for one that goes.
    by_old: HashMap<&'a str, Option<&'a str>>,
    /// Those that stay, from the top down, by their new names.
    kept: Vec<&'a str>,
}

impl<'a> Renamed<'a> {
    fn new(old: &[&'a str], copper: &'a [(Layer, Option<LayerId>)]) -> Self {
        let mut by_old: HashMap<_, _> = old.iter().map(|name| (*name, None)).collect();
        let mut kept = vec![];
        for (layer, was) in copper {
            if let Some(name) = was.and_then(|was| old.get(usize::from(was.0))) {
                by_old.insert(*name, Some(&*layer.name));
                kept.push(&*layer.name);
            }
        }
        Self { by_old, kept }
    }

    /// The new name of a layer, or `None` if it goes. What is no copper layer keeps its name.
    fn now<'n>(&'n self, name: &'n str) -> Option<&'n str> {
        self.by_old.get(name).copied().unwrap_or(Some(name))
    }
}
