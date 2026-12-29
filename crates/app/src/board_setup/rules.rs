//! The page of rule areas.

use ecad_model::Board;
use gpui::AnyElement;

use super::grid::Page;

impl Page<'_> {
    pub(super) fn areas(&self, board: &Board) -> Vec<AnyElement> {
        let areas: Vec<_> = board.zones.iter().filter(|zone| zone.keepout.is_some()).collect();
        if areas.is_empty() {
            return vec![self.note("No rule areas.")];
        }
        let rows = areas.iter().map(|area| {
            let keepout = area.keepout.unwrap_or_default();
            let no = |v| if v { "No".to_owned() } else { "Allowed".to_owned() };
            vec![
                area.name.as_deref().unwrap_or("Unnamed").to_owned(),
                no(keepout.tracks),
                no(keepout.vias),
                no(keepout.pads),
                no(keepout.copper),
                no(keepout.footprints),
            ]
        });
        vec![self.grid(&["Name", "Tracks", "Vias", "Pads", "Areas", "Parts"], 1, rows.collect())]
    }
}
