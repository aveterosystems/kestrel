//! What the user chose for the files, and what that asks of `ecad-fab`.

use std::collections::BTreeSet;

use ecad_fab::{Contents, ListChoice, Options, Program};
use ecad_model::{Board, Layer, LayerId, LayerKind, LayerSet, Point};
use serde::{Deserialize, Serialize};

use crate::{
    NAME,
    design::Design,
    export::{panel::PanelChoices, places::Places},
};

/// What is chosen in the Export window. It is remembered between runs and holds for every design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    pub board: bool,
    pub positions: bool,
    pub parts: bool,
    pub zip: bool,
    pub schematic_pdf: bool,
    pub board_pdf: bool,
    pub ipc2581: bool,
    pub odb: bool,
    pub test_netlist: bool,
    /// The board and its parts as a STEP model.
    pub step: bool,
    pub step_parts: bool,
    pub step_copper: bool,
    pub step_silk: bool,
    /// A manufacturing panel of the board, as a KiCad board of its own.
    pub panel: bool,
    pub panel_layout: PanelChoices,
    /// Check the board and the schematic before any file is made, and make none if they have errors.
    pub check_first: bool,
    /// PDFs in the colours of the theme, rather than black and white.
    pub pdf_in_colour: bool,
    /// All layers of the board on one page of its PDF, rather than each on a page of its own.
    pub pdf_together: bool,
    /// The board as large as the paper allows, rather than full size.
    pub pdf_fit: bool,
    /// The frame and title block around the board.
    pub pdf_frame: bool,
    /// Layers for drawings, by their fixed names. A maker does not need them.
    pub drawings: BTreeSet<String>,
    pub origin: Origin,
    pub vias: Vias,
    pub cut_silk: bool,
    pub places: Places,
}

/// Which place is 0, 0 in the files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Origin {
    /// The drill and place origin of the board, if it has one.
    #[default]
    OfBoard,
    Zero,
}

/// Whether the solder mask covers vias.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Vias {
    #[default]
    AsOnBoard,
    Covered,
    Open,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            board: true,
            positions: true,
            parts: true,
            zip: false,
            schematic_pdf: false,
            board_pdf: false,
            ipc2581: false,
            odb: false,
            test_netlist: false,
            step: false,
            step_parts: true,
            step_copper: false,
            step_silk: false,
            panel: false,
            panel_layout: PanelChoices::default(),
            check_first: false,
            pdf_in_colour: true,
            pdf_together: false,
            pdf_fit: false,
            pdf_frame: true,
            drawings: BTreeSet::new(),
            origin: Origin::default(),
            vias: Vias::default(),
            cut_silk: false,
            places: Places::default(),
        }
    }
}

impl Choices {
    /// Whether any file is asked for.
    pub(super) fn has_any(&self) -> bool {
        self.board
            || self.positions
            || self.parts
            || self.schematic_pdf
            || self.board_pdf
            || self.ipc2581
            || self.odb
            || self.test_netlist
            || self.step
            || self.panel
    }

    /// What to make of a design. `without` are layers that a maker needs and that are left out all the same, and
    /// `list` is what the bill of materials has on screen.
    pub(super) fn options(
        &self,
        design: &Design,
        without: LayerSet,
        list: ListChoice,
        not_read: Vec<String>,
    ) -> Options {
        let program = Program {
            vendor: NAME.into(),
            name: NAME.into(),
            version: env!("CARGO_PKG_VERSION").into(),
        };
        let origin = match self.origin {
            Origin::OfBoard => design.board.drill_origin.unwrap_or(Point::ZERO),
            Origin::Zero => Point::ZERO,
        };
        Options {
            contents: Contents {
                board: self.board,
                positions: self.positions,
                parts: self.parts,
                ipc2581: self.ipc2581,
                odb: self.odb,
                test_netlist: self.test_netlist,
            },
            layers: self.layers(&design.board, without),
            origin,
            tented: match self.vias {
                Vias::AsOnBoard => None,
                Vias::Covered => Some(true),
                Vias::Open => Some(false),
            },
            cut_silk: self.cut_silk,
            list,
            not_read,
            ..Options::new(&design.name, program)
        }
    }

    fn layers(&self, board: &Board, without: LayerSet) -> LayerSet {
        let all = board
            .layers
            .iter()
            .enumerate()
            .map(|(i, layer)| (LayerId(i as u8), layer));
        all.filter(|(id, layer)| self.has_layer(*id, layer, without))
            .map(|(id, _)| id)
            .collect()
    }

    /// Whether there will be a file of a layer.
    pub(super) fn has_layer(&self, id: LayerId, layer: &Layer, without: LayerSet) -> bool {
        if is_needed(layer) {
            !without.contains(id)
        } else {
            self.drawings.contains(&*layer.name)
        }
    }
}

/// Whether nobody could make the board without this layer.
pub(super) fn is_needed(layer: &Layer) -> bool {
    matches!(
        layer.kind,
        LayerKind::Copper(_) | LayerKind::Mask | LayerKind::Paste | LayerKind::Silk | LayerKind::Edge
    )
}
