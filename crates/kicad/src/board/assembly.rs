//! Puts a board together from its header and its items.

use std::sync::Arc;

use ecad_model::{Board, Net, NetClass, NetClasses};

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
    let (header, project, item_nodes) = Header::read(root, project, &layers.list, &mut notes);
    let reader = Reader {
        version,
        layers,
        nets: NetTable::read(tree, version),
        mask_margin: header.limits.mask_margin,
    };
    let mut items = read_items(&reader, &item_nodes);
    items.notes.merge(notes);
    items.settle_rings(&reader.layers);

    let net_settings = Arc::new(project.nets);
    let mut classes = NetClasses::new(net_settings.clone());
    let net = |name: &Arc<str>| Net {
        name: name.clone(),
        class: classes.place_of(name),
    };
    let nets: Vec<Net> = reader.nets.names.iter().map(net).collect();
    let classes = classes.into_values();
    size_holes(&mut items, &nets, &classes);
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
        grid_origin: header.grid_origin,
        limits: Arc::new(header.limits),
        net_settings,
        classes: Arc::new(classes),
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
        dimensions: Arc::new(items.dimensions.into_iter().collect()),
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
