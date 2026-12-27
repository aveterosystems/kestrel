//! What is drawn round the changes of a proposal: green round what is new, amber round what is other, and red where
//! something was.

use std::sync::Arc;

use ecad_edit::{
    Change, Item,
    schematic::{self, SheetItem},
};
use ecad_model::{Board, Schematic};
use ecad_render::{Mark, SheetScene, Tone};

use crate::{
    compare::{outline, rectangle},
    design::Design,
};

/// So many new things are outlined on any drawing.
const FEW: usize = 50;

/// On a board that is mostly new, green would only hide which layer everything is on.
pub(super) fn on_board(before: &Board, after: &Board, change: &Change) -> Vec<Mark> {
    let new = change.added.len();
    let is_mostly_new = new > FEW && 2 * new > after.tracks.len() + after.vias.len();
    let new = if is_mostly_new { &vec![] } else { &change.added };
    // A box round a part says that it has moved, and not that its pads have teardrops now. No part comes or goes in a
    // draft, so their numbers hold.
    let place = |board: &Board, n: u32| board.footprints.get(n as usize).map(|part| (part.place, part.side));
    let stays = |item: &Item| matches!(*item, Item::Footprint(n) if place(before, n) == place(after, n));
    let changed: Vec<Item> = change.changed.iter().filter(|item| !stays(item)).copied().collect();
    let all = [
        (before, &change.removed, Tone::Error),
        (after, &changed, Tone::Changed),
        (after, new, Tone::Added),
    ];
    let round = |(board, items, tone): (_, &Vec<_>, _)| {
        let marks = items.iter().flat_map(move |item| outline(board, *item, tone));
        marks.collect::<Vec<Mark>>()
    };
    all.into_iter().flat_map(round).collect()
}

/// Round the symbols, labels and texts of each use of a sheet. The wires are left out, as they go where the symbols are.
/// A sheet that is mostly new has only what isn't new marked.
pub(super) fn on_sheets(before: &Schematic, after: &Design, change: &schematic::Change) -> Vec<(usize, Mark)> {
    let is_mostly_new = |sheet: u32| {
        let new = change.added.iter().filter(|item| item.sheet == sheet).count();
        let all = after
            .schematic
            .sheets
            .get(sheet as usize)
            .map_or(0, |sheet| sheet.symbols.len() + sheet.wires.len());
        new > FEW && 2 * new > all
    };
    let mut marks = Vec::new();
    for (at, scene) in after.sheets.iter().enumerate() {
        let (Some(scene), Some(instance)) = (scene, after.schematic.instances.get(at)) else {
            continue;
        };
        let here = |item: &&SheetItem| {
            item.sheet as usize == instance.sheet
                && !matches!(item.item, ecad_nets::Item::Wire(_) | ecad_nets::Item::Junction(_))
        };
        let mut mark = |scene: &SheetScene, items: &[SheetItem], tone: Tone| {
            let round = items
                .iter()
                .filter(here)
                .flat_map(|item| rectangle(scene.item_bounds(item.item), tone));
            marks.extend(round.map(|mark| (at, mark)));
        };
        mark(scene, &change.changed, Tone::Changed);
        if !is_mostly_new(instance.sheet as u32) {
            mark(scene, &change.added, Tone::Added);
        }
        if change.removed.iter().any(|item| here(&item))
            && let Some(was) = before.instances.iter().position(|was| was.path == instance.path)
            && let Some(old) = SheetScene::styled(
                before,
                was,
                &Arc::new(ecad_nets::Nets::build(before)),
                after.sheet_style.clone(),
            )
        {
            mark(&old, &change.removed, Tone::Error);
        }
    }
    marks
}
