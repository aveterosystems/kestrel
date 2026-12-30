//! The two sides of a clearance: their names, and the drawing of what they keep from each other.

use ecad_rules::{CopperKind, Sides};
use gpui::AnyElement;

use crate::{
    figures::{self, Length},
    settings_window::WIDE,
    workspace::Workspace,
};

impl Workspace {
    /// Such as "USB_DIFF to Default".
    pub(super) fn sides_in_words(&self, sides: Sides) -> String {
        let [a, b] = self.names_of_sides(sides);
        match sides {
            Sides::Classes(..) => format!("{a} to {b}"),
            Sides::Kinds(..) => format!("{a} to {}", b.to_lowercase()),
        }
    }

    fn names_of_sides(&self, sides: Sides) -> [String; 2] {
        let class = |n: u32| {
            let class = self.design.board.classes.get(n as usize);
            class.map_or("Default".to_owned(), |class| class.name.to_string())
        };
        match sides {
            Sides::Classes(a, b) => [class(a), class(b)],
            Sides::Kinds(a, b) => [kind_name(a).to_owned(), kind_name(b).to_owned()],
        }
    }

    /// Two tracks with the clearance that is picked in the grid, or the first of it.
    pub(crate) fn drawn_clearance(&self) -> Option<AnyElement> {
        let grid = self.design_rules.grid.as_ref()?;
        let mut all = grid.rows.iter().flatten();
        let first = all.clone().next();
        let picked = all.find(|(sides, _)| self.design_rules.picked == Some(*sides));
        let (sides, between) = picked.or(first)?;
        let gap = Length {
            nm: between.least,
            words: self.unit().full(between.least as f64, 3).into(),
        };
        let names = self.names_of_sides(*sides).map(Into::into);
        Some(figures::between(&self.inks(), names, &gap).show(WIDE))
    }
}

pub(super) fn kind_name(kind: CopperKind) -> &'static str {
    match kind {
        CopperKind::Track => "Track",
        CopperKind::Pad => "Pad",
        CopperKind::Via => "Via",
        CopperKind::Area => "Area",
    }
}
