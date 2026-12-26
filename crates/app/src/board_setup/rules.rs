//! The pages of design rules.

use ecad_model::{Board, NetClass, Nm};
use gpui::AnyElement;

use super::grid::Page;

impl Page<'_> {
    pub(super) fn between_classes(&self, classes: &[NetClass]) -> Vec<AnyElement> {
        let mut titles = vec![""];
        titles.extend(classes.iter().map(|c| &*c.name));
        let rows = classes.iter().enumerate().map(|(i, a)| {
            let mut row = vec![a.name.to_string()];
            row.extend(classes.iter().enumerate().map(|(j, b)| {
                if j > i {
                    String::new()
                } else {
                    self.show(a.clearance.max(b.clearance))
                }
            }));
            row
        });
        vec![
            self.grid(&titles, 1, rows.collect()),
            self.note("Each value is the larger clearance of the two classes. They follow from the net classes."),
        ]
    }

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

    pub(super) fn limits(&self, board: &Board) -> Vec<AnyElement> {
        let rows = limits(board).map(|(name, limit)| vec![name.to_owned(), self.show(limit)]);
        vec![
            self.grid(&["Limit", "Value"], 1, rows.into()),
            self.note("Your board maker's limits. A dash means not set."),
        ]
    }
}

fn limits(board: &Board) -> [(&'static str, Option<Nm>); 8] {
    let limits = &board.limits;
    [
        ("Clearance", limits.clearance),
        ("Track width", limits.track_width),
        ("Via size", limits.via_size),
        ("Annular ring", limits.annular_ring),
        ("Hole", limits.hole),
        ("Hole to hole", limits.hole_to_hole),
        ("Hole to copper", limits.hole_clearance),
        ("Copper to edge", limits.edge_clearance),
    ]
}
