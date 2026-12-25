//! The layers of the product in their order through the board, and the matrix file that lists them.

use std::fmt::Write;

use ecad_model::{Board, CopperUse, LayerId, LayerKind, Side, StackKind};

use crate::drill::Pass;

/// One layer of the product.
pub(super) struct OdbLayer {
    /// Its folder's name, which the matrix has in capitals.
    pub name: String,
    pub kind: &'static str,
    pub of: Of,
}

/// What a layer holds.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Of {
    Board(LayerId),
    /// The holes of one pass of the drill, by its place in the list of passes.
    Drill(usize),
    Parts(Side),
    /// A sheet between copper layers, by its place in the stack.
    Sheet(usize),
}

/// Every layer: the parts on top, the stack from top to bottom, the parts below, then drawings and drills.
pub(super) fn layers(board: &Board, passes: &[Pass]) -> Vec<OdbLayer> {
    let mut out = vec![parts(Side::Top)];
    let drawn = |id: LayerId| {
        let layer = &board.layers[usize::from(id.0)];
        OdbLayer {
            name: folder_name(&layer.name),
            kind: kind(layer.kind),
            of: Of::Board(id),
        }
    };
    let ids = || (0..board.layers.len().min(128)).map(|i| LayerId(i as u8));
    let on = |side: Side, kinds: [LayerKind; 3]| {
        let mut ids: Vec<LayerId> = vec![];
        for kind in kinds {
            ids.extend(ids_of(board, kind, side));
        }
        ids
    };
    let finish = [LayerKind::Silk, LayerKind::Paste, LayerKind::Mask];
    out.extend(on(Side::Top, finish).into_iter().map(drawn));
    let copper: Vec<LayerId> = board.copper().collect();
    if board.stackup.iter().any(|s| matches!(s.kind, StackKind::Copper(_))) {
        for (i, sheet) in board.stackup.iter().enumerate() {
            match sheet.kind {
                StackKind::Copper(id) if copper.contains(&id) => out.push(drawn(id)),
                StackKind::Core | StackKind::Prepreg => out.push(OdbLayer {
                    name: folder_name(&sheet.name),
                    kind: "DIELECTRIC",
                    of: Of::Sheet(i),
                }),
                _ => {}
            }
        }
    } else {
        out.extend(copper.iter().map(|&id| drawn(id)));
    }
    let mut bottom = finish;
    bottom.reverse();
    out.extend(on(Side::Bottom, bottom).into_iter().map(drawn));
    let is_listed = |id: LayerId, out: &[OdbLayer]| out.iter().any(|l| l.of == Of::Board(id));
    for id in ids() {
        if !is_listed(id, &out) {
            out.push(drawn(id));
        }
    }
    for (i, pass) in passes.iter().enumerate().filter(|(_, p)| !p.tools.is_empty()) {
        out.push(OdbLayer {
            name: folder_name(&format!("drill_{}", pass.name())),
            kind: "DRILL",
            of: Of::Drill(i),
        });
    }
    out.push(parts(Side::Bottom));
    out
}

/// The matrix file.
pub(super) fn matrix(board: &Board, layers: &[OdbLayer], passes: &[Pass]) -> String {
    let mut out = String::from("STEP {\n    COL=1\n    NAME=PCB\n}\n");
    let copper: Vec<LayerId> = board.copper().collect();
    let copper_name = |number: usize| {
        let id = copper.get(number.saturating_sub(1)).copied();
        id.map(|id| folder_name(&board.layers[usize::from(id.0)].name).to_uppercase())
    };
    for (row, layer) in layers.iter().enumerate() {
        let context = match layer.kind {
            "DOCUMENT" => "MISC",
            _ => "BOARD",
        };
        let _ = write!(
            out,
            "\nLAYER {{\n    ROW={}\n    CONTEXT={context}\n    TYPE={}\n    NAME={}\n    POLARITY=POSITIVE\n",
            row + 1,
            layer.kind,
            layer.name.to_uppercase()
        );
        match layer.of {
            Of::Drill(i) => {
                let (from, to) = (copper_name(passes[i].from), copper_name(passes[i].to));
                let _ = write!(
                    out,
                    "    START_NAME={}\n    END_NAME={}\n",
                    from.unwrap_or_default(),
                    to.unwrap_or_default()
                );
            }
            Of::Sheet(i) => {
                let core = board.stackup[i].kind == StackKind::Core;
                let _ = writeln!(out, "    DIELECTRIC_TYPE={}", if core { "CORE" } else { "PREPREG" });
            }
            _ => {}
        }
        out.push_str("}\n");
    }
    out
}

/// A name ODB++ accepts for a folder: lower case, with no spaces or slashes.
pub(super) fn folder_name(name: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_+-.".contains(c);
    name.to_lowercase()
        .chars()
        .map(|c| if plain(c) { c } else { '_' })
        .collect()
}

fn parts(side: Side) -> OdbLayer {
    let name = if side == Side::Top { "comp_+_top" } else { "comp_+_bot" };
    OdbLayer {
        name: name.to_owned(),
        kind: "COMPONENT",
        of: Of::Parts(side),
    }
}

fn ids_of(board: &Board, kind: LayerKind, side: Side) -> impl Iterator<Item = LayerId> + '_ {
    let found = board
        .layers
        .iter()
        .enumerate()
        .filter(move |(_, l)| l.kind == kind && l.side == side);
    found.map(|(i, _)| LayerId(i as u8))
}

fn kind(kind: LayerKind) -> &'static str {
    match kind {
        LayerKind::Copper(CopperUse::Power) => "POWER_GROUND",
        LayerKind::Copper(CopperUse::Mixed) => "MIXED",
        LayerKind::Copper(_) => "SIGNAL",
        LayerKind::Silk => "SILK_SCREEN",
        LayerKind::Mask => "SOLDER_MASK",
        LayerKind::Paste => "SOLDER_PASTE",
        _ => "DOCUMENT",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_names_of_folders() {
        assert_eq!(folder_name("F.SilkS"), "f.silks");
        assert_eq!(folder_name("dielectric 1"), "dielectric_1");
        assert_eq!(folder_name("In1/Cu:x"), "in1_cu_x");
    }
}
