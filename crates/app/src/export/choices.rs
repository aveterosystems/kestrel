//! What the user chose for the files, and what that asks of `ecad-fab`.

use std::collections::BTreeSet;

use ecad_fab::{Column, Contents, Options, Program};
use ecad_kicad::Plotting;
use ecad_model::{Board, Layer, LayerId, LayerKind, LayerSet, Point};
use serde::{Deserialize, Serialize};

use crate::{NAME, design::Design, export::places::Places};

/// What is chosen in the Export window. It is remembered between runs and holds for every design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    pub board: bool,
    pub positions: bool,
    pub parts: bool,
    pub zip: bool,
    /// Layers for drawings, by their fixed names. A maker does not need them.
    pub drawings: BTreeSet<String>,
    pub origin: Origin,
    pub vias: Vias,
    pub cut_silk: bool,
    /// The columns of the parts list beside the references and their number, by their titles.
    pub columns: BTreeSet<String>,
    pub list_not_fitted: bool,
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

const VALUE: &str = "Value";
const FOOTPRINT: &str = "Footprint";
const DESCRIPTION: &str = "Description";
const DO_NOT_FIT: &str = "Do not fit";

impl Default for Choices {
    fn default() -> Self {
        Self {
            board: true,
            positions: true,
            parts: true,
            zip: false,
            drawings: BTreeSet::new(),
            origin: Origin::default(),
            vias: Vias::default(),
            cut_silk: false,
            columns: [VALUE, FOOTPRINT, DO_NOT_FIT].map(str::to_owned).into(),
            list_not_fitted: true,
            places: Places::default(),
        }
    }
}

impl Choices {
    /// Whether any file is asked for.
    pub(super) fn has_any(&self) -> bool {
        self.board || self.positions || self.parts
    }

    /// What to make of a design. `without` are layers that a maker needs and that are left out all the same.
    pub(super) fn options(&self, design: &Design, without: LayerSet, not_read: Vec<String>) -> Options {
        let program = Program {
            vendor: NAME.into(),
            name: NAME.into(),
            version: env!("CARGO_PKG_VERSION").into(),
        };
        let asked = plotting(design);
        let [tent_top, tent_bottom] = match self.vias {
            Vias::AsOnBoard => asked.covers_vias,
            Vias::Covered => [true; 2],
            Vias::Open => [false; 2],
        };
        let origin = match self.origin {
            Origin::OfBoard => asked.origin.unwrap_or(Point::ZERO),
            Origin::Zero => Point::ZERO,
        };
        let listed = columns_of(&design.board)
            .into_iter()
            .filter(|name| self.columns.contains(name));
        let columns = [Column::References, Column::Quantity];
        Options {
            contents: Contents {
                board: self.board,
                positions: self.positions,
                parts: self.parts,
            },
            layers: self.layers(&design.board, without),
            origin,
            tent_top,
            tent_bottom,
            cut_silk: self.cut_silk,
            columns: columns.into_iter().chain(listed.map(column)).collect(),
            list_not_fitted: self.list_not_fitted,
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

/// What the file of the board asks for. The example has no file, and then it is what KiCad gives a new board.
pub(super) fn plotting(design: &Design) -> Plotting {
    design.file.as_ref().map(|file| file.plotting()).unwrap_or_default()
}

/// Whether nobody could make the board without this layer.
pub(super) fn is_needed(layer: &Layer) -> bool {
    matches!(
        layer.kind,
        LayerKind::Copper(_) | LayerKind::Mask | LayerKind::Paste | LayerKind::Silk | LayerKind::Edge
    )
}

/// The titles of the columns that the parts list of a board can have, in their order. The properties are those that
/// some part has, such as the maker's number.
pub(super) fn columns_of(board: &Board) -> Vec<String> {
    const KNOWN: [&str; 4] = ["Reference", VALUE, FOOTPRINT, DESCRIPTION];
    let properties = board.footprints.iter().flat_map(|part| &part.properties);
    let own: BTreeSet<&str> = properties
        .filter(|p| !p.value.is_empty() && !KNOWN.contains(&&*p.name))
        .map(|p| &*p.name)
        // KiCad's notes for itself.
        .filter(|name| !name.starts_with("ki_") && !["Sheetname", "Sheetfile"].contains(name))
        .collect();
    let fixed = [VALUE, FOOTPRINT, DESCRIPTION];
    let all = fixed.into_iter().chain(own).chain([DO_NOT_FIT]);
    all.map(str::to_owned).collect()
}

fn column(title: String) -> Column {
    match title.as_str() {
        VALUE => Column::Value,
        FOOTPRINT => Column::Footprint,
        DESCRIPTION => Column::Description,
        DO_NOT_FIT => Column::DoNotFit,
        _ => Column::Property(title.into()),
    }
}
