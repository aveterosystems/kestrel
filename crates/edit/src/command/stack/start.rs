//! A stack for a board whose file has none, as KiCad's board setup would start with.
//!
//! Ported from `BOARD_STACKUP::BuildDefaultStackupList` in KiCad's `pcbnew/board_stackup_manager/board_stackup.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::*;

use super::Error;

/// Copper of one ounce, and solder mask, as KiCad has them.
const COPPER: Nm = 35_000;
const MASK: Nm = 10_000;

/// Copper and mask of the usual thickness, with the rest of the board shared out evenly between them.
pub(super) fn even(board: &Board) -> Result<Vec<StackLayer>, Error> {
    let copper: Vec<LayerId> = board.copper().collect();
    if copper.len() < 2 {
        return Err(Error::Unfit("A layer stack needs at least two copper layers."));
    }
    let (mut stack, bottom) = finishes(board);
    let gaps = copper.len() as Nm - 1;
    let finishes = stack.iter().chain(&bottom).map(|sheet| sheet.thickness);
    let covered = COPPER * copper.len() as Nm + finishes.sum::<Nm>();
    let gap = (board.thickness - covered) / gaps;
    if gap <= 0 {
        return Err(Error::Unfit("The board is too thin for this many copper layers."));
    }
    for (n, layer) in copper.iter().enumerate() {
        let name = board.layers[layer.0 as usize].name.clone();
        stack.push(sheet(name, StackKind::Copper(*layer), COPPER));
        if n as Nm == gaps {
            break;
        }
        let kind = if n % 2 == 0 {
            StackKind::Core
        } else {
            StackKind::Prepreg
        };
        stack.push(StackLayer {
            material: Some("FR4".into()),
            permittivity: Some(4.5),
            loss_tangent: Some(0.02),
            ..sheet(format!("dielectric {}", n + 1).into(), kind, gap)
        });
    }
    stack.extend(bottom);
    Ok(stack)
}

/// Print, paste and mask above the copper, and the same below it.
pub(super) fn finishes(board: &Board) -> (Vec<StackLayer>, Vec<StackLayer>) {
    let outside = |names: [&str; 3]| {
        let layers = names.into_iter().filter_map(|name| board.layer(name));
        layers.map(|layer| finish(&board.layers[layer.0 as usize])).collect()
    };
    (
        outside(["F.SilkS", "F.Paste", "F.Mask"]),
        outside(["B.Mask", "B.Paste", "B.SilkS"]),
    )
}

fn finish(layer: &Layer) -> StackLayer {
    let thickness = if layer.kind == LayerKind::Mask { MASK } else { 0 };
    sheet(layer.name.clone(), StackKind::Finish, thickness)
}

fn sheet(name: Arc<str>, kind: StackKind, thickness: Nm) -> StackLayer {
    StackLayer {
        name,
        kind,
        thickness,
        material: None,
        colour: None,
        permittivity: None,
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: Default::default(),
    }
}
