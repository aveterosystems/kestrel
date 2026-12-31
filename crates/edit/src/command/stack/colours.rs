//! The colours of solder mask and silkscreen, which the stack has for each side.

use std::sync::Arc;

use ecad_model::*;

use super::Error;

pub(super) fn set(
    board: &mut Board,
    kind: LayerKind,
    side: Option<Side>,
    colour: &Option<Arc<str>>,
) -> Result<(), Error> {
    if board.stackup.is_empty() {
        // An even one is a guess, and simulation would take its figures for the board's own.
        return Err(Error::Unfit(
            "This board has no layer stack to keep the colour in. Start one in Board setup.",
        ));
    }
    let layers = board.layers.clone();
    let is_meant = |sheet: &StackLayer| {
        let layer = layers.iter().find(|layer| layer.name == sheet.name);
        layer.is_some_and(|layer| layer.kind == kind && side.is_none_or(|side| layer.side == side))
    };
    let mut found = false;
    for sheet in Arc::make_mut(&mut board.stackup).iter_mut().filter(|s| is_meant(s)) {
        sheet.colour.clone_from(colour);
        found = true;
    }
    match (found, kind) {
        (true, _) => Ok(()),
        (false, LayerKind::Mask) => Err(Error::Unfit("The layer stack has no solder mask to colour.")),
        (false, _) => Err(Error::Unfit("The layer stack has no silkscreen to colour.")),
    }
}
