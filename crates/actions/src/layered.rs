//! A board with other copper layers. KiCad names the inner ones by their place, so nearly everything in the file
//! changes and it is read again. From then on the board belongs to that file.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use ecad_edit::Relayered;
use ecad_kicad::{LoadedBoard, load_settings};
use ecad_model::{Board, DesignSettings, LayerId};

/// The file a board belongs to, as it was read.
#[derive(Clone)]
pub struct BoardFile {
    pub path: PathBuf,
    pub loaded: Arc<LoadedBoard>,
}

/// What goes with a draft whose board has got other copper layers, in place of what it began with.
pub struct Layered {
    pub file: BoardFile,
    pub settings: DesignSettings,
    /// The name that each copper layer has now, by the one it had when the draft began. Those that went aren't in it.
    pub names: BTreeMap<String, String>,
}

impl BoardFile {
    /// The board with the layers of a plan, and what belongs to it from then on. `names` is what its layers are called
    /// so far, and `settings` what the project asks of it.
    pub(crate) fn relayered(
        &self,
        board: &Board,
        plan: &Relayered,
        settings: &DesignSettings,
        names: Option<&BTreeMap<String, String>>,
    ) -> Result<(Board, Layered), String> {
        let why = |error: ecad_kicad::Error| error.to_string();
        let loaded = ecad_kicad::relayer(&self.loaded, board, &plan.copper, &plan.sheets, &self.path).map_err(why)?;
        let settings = DesignSettings {
            custom_rules: settings.custom_rules.clone(),
            library_footprints: settings.library_footprints.clone(),
            ..load_settings(&self.path, &loaded).map_err(why)?
        };
        let mut new = plan.completed(board, loaded.board.clone());
        new.check_settings = loaded.check_settings_from(&self.loaded, board).map_err(why)?;
        let file = Self {
            path: self.path.clone(),
            loaded: Arc::new(loaded),
        };
        let names = renamed(board, plan, names);
        Ok((new, Layered { file, settings, names }))
    }
}

/// What the layers are called after a plan, by what they were called at first.
fn renamed(board: &Board, plan: &Relayered, so_far: Option<&BTreeMap<String, String>>) -> BTreeMap<String, String> {
    let name = |layer: LayerId| board.layers[usize::from(layer.0)].name.to_string();
    let step = plan
        .copper
        .iter()
        .filter_map(|(new, was)| Some((name((*was)?), new.name.to_string())));
    let step: BTreeMap<String, String> = step.collect();
    match so_far {
        None => step,
        Some(names) => {
            let through = names
                .iter()
                .filter_map(|(first, now)| Some((first.clone(), step.get(now)?.clone())));
            through.collect()
        }
    }
}
