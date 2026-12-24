//! The pages of design rules.

use ecad_model::{Board, NetClass, Nm};
use gpui::AnyElement;

use super::grid::Page;
use crate::design::Design;

impl Page<'_> {
    pub(super) fn classes(&self, design: &Design) -> Vec<AnyElement> {
        let board = &design.board;
        let mut sizes = vec![0usize; board.classes.len()];
        for id in &design.facts.net_list {
            let class = board.nets.get(id.0 as usize).map(|net| net.class as usize);
            if let Some(size) = class.and_then(|c| sizes.get_mut(c)) {
                *size += 1;
            }
        }
        let rows = board.classes.iter().zip(sizes).map(|(class, nets)| {
            let mut row = vec![class.name.to_string(), nets.to_string()];
            let own = [
                class.clearance,
                class.track_width,
                class.via_size,
                class.via_drill,
                class.pair_width,
                class.pair_gap,
            ];
            row.extend(own.map(|v| self.show(v)));
            row
        });
        let titles = [
            "Name",
            "Nets",
            "Clearance",
            "Track",
            "Via",
            "Via hole",
            "Pair track",
            "Pair gap",
        ];
        vec![
            self.grid(&titles, 1, rows.collect()),
            self.note("When rules disagree, an area wins, then a value between two classes, then the class."),
            self.note("These come from the design. Changing them here is not built yet."),
        ]
    }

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
            self.note("Each number is the larger clearance of the two classes. Setting your own is not built yet."),
        ]
    }

    pub(super) fn areas(&self, board: &Board) -> Vec<AnyElement> {
        let areas: Vec<_> = board.zones.iter().filter(|zone| zone.keepout.is_some()).collect();
        if areas.is_empty() {
            return vec![self.note("This design has no rule areas.")];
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
            self.note("What your board maker can produce. A dash means the design does not say."),
        ]
    }
}

fn limits(board: &Board) -> [(&'static str, Option<Nm>); 8] {
    let limits = &board.limits;
    [
        ("Clearance", limits.clearance),
        ("Track width", limits.track_width),
        ("Via size", limits.via_size),
        ("Copper ring", limits.annular_ring),
        ("Hole", limits.hole),
        ("Hole to hole", limits.hole_to_hole),
        ("Hole to copper", limits.hole_clearance),
        ("Copper to edge", limits.edge_clearance),
    ]
}
