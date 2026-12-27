//! Groups in the window: anything in one selects all of it, and going inside selects what is in there by itself.

use std::collections::HashSet;

use ecad_edit::{Groups, Item, body, dimension_number};
use ecad_model::Rect;
use gpui::Context;

use crate::{
    dimensions::with_whole_dimensions,
    workspace::{Selection, Workspace},
};

/// What the groups of the board make of the selection. Worked out anew whenever either has changed.
#[derive(Default)]
pub(crate) struct Grouped {
    /// The group that was gone into. Everything that is selected is in there.
    inside: Option<u32>,
    /// The group that is selected, when nothing else is.
    whole: Option<u32>,
    /// Some of what is selected is in a group, or in one inside of that which was gone into.
    any: bool,
}

impl Workspace {
    /// The same with all of every group and dimension that any of it is in. Whoever builds a board by hand places single parts.
    pub(crate) fn with_groups(&self, pick: Selection) -> Selection {
        let things = pick.things();
        if things.is_empty() || self.assembly.is_some() {
            return pick;
        }
        let (board, inside) = (&self.design.board, self.editing.grouped.inside);
        with_whole_dimensions(board, Selection::of(Groups::on(board).whole_around(things, inside)))
    }

    /// What a box that takes whole things holds of these: a group or dimension only when all of it is in there.
    pub(crate) fn whole_in_box(&self, pick: Selection, area: Rect) -> Selection {
        let board = &self.design.board;
        let is_out = |i: &Item| {
            let place = body(board, *i);
            !area.contains(place.min) || !area.contains(place.max)
        };
        let (groups, inside) = (Groups::on(board), self.editing.grouped.inside);
        let group = |i: &Item| groups.outermost(*i, inside).or_else(|| dimension_number(board, *i));
        let all = self.with_groups(pick).things();
        let torn: HashSet<u32> = all.iter().filter(|i| is_out(i)).filter_map(group).collect();
        let fits = |i: &Item| group(i).is_none_or(|g| !torn.contains(&g));
        Selection::of(all.into_iter().filter(fits))
    }

    /// What a click on something in the group that is selected goes in to. `None` when that is not selected.
    pub(crate) fn step_inside(&mut self, thing: Item) -> Option<Selection> {
        let grouped = &mut self.editing.grouped;
        let group = grouped.whole?;
        if Groups::on(&self.design.board).outermost(thing, grouped.inside) != Some(group) {
            return None;
        }
        grouped.inside = Some(group);
        Some(self.with_groups(Selection::of([thing])))
    }

    /// Goes inside the group that is selected, so that a click means one of its things. False when none is.
    pub(crate) fn go_inside(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(group) = self.editing.grouped.whole.filter(|_| self.can_edit()) else {
            return false;
        };
        self.editing.grouped.inside = Some(group);
        self.find_groups();
        cx.notify();
        true
    }

    /// Goes back out of the group, which is then selected as a whole. False when none was gone into.
    pub(crate) fn go_outside(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(group) = self.editing.grouped.inside.take() else {
            return false;
        };
        let groups = Groups::on(&self.design.board);
        let around = groups.above(group).first().copied();
        let all = Selection::of(groups.items(group));
        self.editing.grouped.inside = around;
        self.select(all, true, cx);
        true
    }

    /// Works out where the selection stands. Whoever selects something outside of a group leaves it.
    pub(crate) fn find_groups(&mut self) {
        let things = self.selection.things();
        let groups = Groups::on(&self.design.board);
        let holds = |g: &u32| !things.is_empty() && things.iter().all(|&i| groups.around(i).contains(g));
        let inside = self.editing.grouped.inside.filter(holds);
        let mut found = things.iter().map(|&i| groups.outermost(i, inside));
        let first = found.next().flatten();
        let one = first.filter(|_| found.all(|g| g == first));
        self.editing.grouped = Grouped {
            inside,
            whole: one.filter(|&g| groups.items(g).len() == things.len()),
            any: things.iter().any(|&i| groups.outermost(i, inside).is_some()),
        };
    }

    /// Whether just one group is selected.
    pub(crate) fn is_group(&self) -> bool {
        self.editing.grouped.whole.is_some()
    }

    pub(crate) fn has_groups(&self) -> bool {
        self.editing.grouped.any
    }

    /// What to call the group that is selected.
    pub(crate) fn group_name(&self) -> Option<String> {
        let name = self.name_of_group(self.editing.grouped.whole?);
        Some(name.unwrap_or("Group").to_owned())
    }

    /// Where a click now selects single things, in words.
    pub(crate) fn inside_in_words(&self) -> Option<String> {
        let name = self.name_of_group(self.editing.grouped.inside?);
        Some(format!("Inside {}", name.unwrap_or("a group")))
    }

    fn name_of_group(&self, group: u32) -> Option<&str> {
        let found = self.design.board.groups.iter().find(|g| g.src == Some(group))?;
        Some(&*found.name).filter(|name| !name.is_empty())
    }
}
