//! Puts a board together from its header and its items.

use std::sync::Arc;

use ecad_model::{Board, Net, NetClass};

use super::header::Header;
use super::items::{Items, read_items};
use super::layers::LayerTable;
use super::nets::NetTable;
use super::reader::Reader;
use crate::notes::{Note, Notes};
use crate::project::Project;
use crate::{BOARD_VERSION, Tree};

/// The hole of a via when neither it nor its net class says.
const USUAL_VIA_DRILL: i64 = 300_000;

pub(super) fn read_board(tree: &Tree, project: Option<Project>) -> (Board, Vec<Note>) {
    let root = tree.root();
    let version = tree.version();
    let mut notes = Notes::default();
    if version > BOARD_VERSION {
        notes.problem("a newer file format than this version supports", root);
    }
    let layers = LayerTable::read(root.get("layers"), version, &mut notes);
    let (header, mut project, item_nodes) = Header::read(root, project, &layers.list, &mut notes);
    let reader = Reader {
        version,
        layers,
        nets: NetTable::read(tree, version),
        mask_margin: header.limits.mask_margin,
    };
    let mut items = read_items(&reader, &item_nodes);
    items.notes.merge(notes);
    items.settle_rings(&reader.layers);

    let nets: Vec<Net> = reader
        .nets
        .names
        .iter()
        .map(|name| Net {
            name: name.clone(),
            class: project.class_of(name),
        })
        .collect();
    size_holes(&mut items, &nets, &project.classes);
    let board = Board {
        thickness: header.thickness,
        title: header.title,
        variables: Arc::new(project.variables),
        layers: Arc::new(reader.layers.list),
        stackup: Arc::new(header.stackup),
        finish: header.finish,
        special: header.special,
        cover: header.cover,
        drill_origin: header.drill_origin,
        limits: Arc::new(header.limits),
        classes: Arc::new(project.classes),
        nets: Arc::new(nets),
        tracks: Arc::new(items.tracks),
        vias: Arc::new(items.vias.into_iter().map(|(via, _)| via).collect()),
        zones: Arc::new(items.zones),
        footprints: Arc::new(
            items
                .footprints
                .into_iter()
                .map(|(footprint, _)| Arc::new(footprint))
                .collect(),
        ),
        shapes: Arc::new(items.shapes),
        texts: Arc::new(items.texts),
        groups: Arc::default(),
        ..Default::default()
    };
    (board, items.notes.finish(tree, 0))
}

/// Vias that give no hole size take it from their net.
fn size_holes(items: &mut Items, nets: &[Net], classes: &[NetClass]) {
    for (via, _) in items.vias.iter_mut().filter(|(via, _)| via.drill == 0) {
        let class = &classes[nets[via.net.0 as usize].class as usize];
        via.drill = class.via_drill.or(classes[0].via_drill).unwrap_or(USUAL_VIA_DRILL);
    }
}
