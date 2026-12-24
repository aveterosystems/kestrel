//! Whether a footprint is still the one in its library.
//!
//! Its texts, its models and what a board may set for itself, such as clearances and mask margins, do not
//! count.
//!
//! shortcut: barcodes, and pads that differ from layer to layer, are not compared, compare them once the model
//! has them.

use ecad_model::{Footprint, FootprintDetails, LayerSet, LibraryFootprint, Pad, PadDetails, PadKind, Side, Source};

use super::super::Scene;
use super::pads::{self, Described};
use super::turned_over::turned_over;
use super::{shapes, zones};

pub(super) fn is_alike(scene: &Scene, own: &Footprint, library: &LibraryFootprint) -> bool {
    let (board, settings) = (scene.board, scene.rules.settings());
    let details = board.origin(own.src).and_then(|src| settings.footprints.get(&src));
    let usual = FootprintDetails::default();
    let details = details.unwrap_or(&usual);
    let is_turned = (own.side == Side::Bottom) != (library.footprint.side == Side::Bottom);
    let turned = is_turned.then(|| turned_over(&library.footprint, board));
    let other = turned.as_ref().unwrap_or(&library.footprint);

    let copper: LayerSet = board.copper().collect();
    let inner: LayerSet = board
        .copper()
        .take(copper.iter().count().saturating_sub(1))
        .skip(1)
        .collect();
    let own_details = |src| board.origin(src).and_then(|src| settings.pads.get(&src));
    let library_details = |src: Source| src.and_then(|src| library.pads.get(&src));
    details.mask_bridges == library.details.mask_bridges
        && details.has_own_layers == library.details.has_own_layers
        && (own.flags.smd, own.flags.through_hole) == (other.flags.smd, other.flags.through_hole)
        && own.net_ties == other.net_ties
        && shapes::are_alike(board, own, other)
        && pads::are_alike(
            &described(own, copper, own_details),
            &described(other, copper, library_details),
            Leeway {
                // A footprint that does not name its layers takes all that the board has.
                may_have: if details.has_own_layers {
                    LayerSet::default()
                } else {
                    inner
                },
                // The board reader has taken away rings that nothing is joined to.
                may_lack: copper,
            },
        )
        && zones::are_alike(own, other, inner)
}

fn described<'a>(
    footprint: &'a Footprint,
    copper: LayerSet,
    details: impl Fn(Source) -> Option<&'a PadDetails>,
) -> Vec<Described<'a>> {
    // Without copper there is nothing to number, whatever the file says. A plated hole has some, even where
    // its rings are gone.
    let is_numbered = |pad: &Pad| match pad.kind {
        PadKind::Through => true,
        PadKind::Unplated => false,
        PadKind::Smd | PadKind::Edge => pad.layers.0 & copper.0 != 0,
    };
    let describe = |pad: &'a Pad| Described {
        pad,
        number: if is_numbered(pad) { &pad.number } else { "" },
        details: details(pad.src).cloned().unwrap_or_default(),
        angle: pad.angle - footprint.place.angle,
    };
    footprint.pads.iter().map(describe).collect()
}

/// The layers on which a board's own copy may differ.
#[derive(Clone, Copy, Default)]
pub(super) struct Leeway {
    pub may_have: LayerSet,
    pub may_lack: LayerSet,
}

impl Leeway {
    pub fn covers(self, own: LayerSet, library: LayerSet) -> bool {
        own.0 & !library.0 & !self.may_have.0 == 0 && library.0 & !own.0 & !self.may_lack.0 == 0
    }
}
