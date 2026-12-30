//! Which references are hidden or shown, before the texts are placed and after.

use ecad_edit::{Command, Error};
use ecad_model::{Board, LayerKind};
use ecad_place::Names;

use super::{Lettering, References};

/// The references that change by the time all is done, by the numbers of their parts.
#[derive(Default)]
pub(super) struct Changed {
    pub shown: Vec<u32>,
    pub hidden: Vec<u32>,
}

/// The parts whose reference on the silkscreen isn't as it is asked for.
pub(super) fn to_turn(board: &Board, asked: &Lettering) -> Vec<u32> {
    let wanted = match asked.references {
        References::Hidden => false,
        References::Shown => true,
        References::Kept => return Vec::new(),
    };
    let is_other = |part: &u32| {
        let properties = board.footprints[*part as usize].properties.iter();
        let name = properties
            .filter(|property| &*property.name == "Reference")
            .find_map(|name| name.text.as_ref());
        name.is_some_and(|text| {
            let layer = board.layers.get(usize::from(text.layer.0));
            text.visible != wanted && layer.is_some_and(|layer| layer.kind == LayerKind::Silk)
        })
    };
    let all = 0..board.footprints.len() as u32;
    all.filter(|&part| asked.is_about_part(part)).filter(is_other).collect()
}

/// The board on which the texts look for their places. `None` when that is the one there is.
pub(super) fn first(board: &Board, references: References, turned: &[u32]) -> Result<Option<Board>, Error> {
    if turned.is_empty() {
        return Ok(None);
    }
    let command = match references {
        References::Shown => Command::ShowNames(turned.to_vec()),
        _ => Command::HideNames(turned.to_vec()),
    };
    Ok(Some(command.on(board)?.board))
}

impl Changed {
    /// Those that were shown and found no place are as they were, and are taken out of what was hidden.
    pub fn new(references: References, mut turned: Vec<u32>, names: &mut Names) -> Self {
        match references {
            References::Hidden => Self {
                hidden: turned,
                ..Self::default()
            },
            References::Shown => {
                let gone = std::mem::take(&mut names.hidden);
                let hidden = gone.iter().copied().filter(|part| !turned.contains(part)).collect();
                turned.retain(|part| !gone.contains(part));
                Self { shown: turned, hidden }
            }
            References::Kept => Self::default(),
        }
    }
}
