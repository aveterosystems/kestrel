//! The dimension that is selected, or the next one that the tool makes, and changing either.

use std::collections::BTreeSet;

use ecad_dimension::{Grip, drag, number, settle};
use ecad_edit::{Command, Item, dimension_number};
use ecad_model::{Board, Dimension, DimensionKind, DimensionUnit, Point};
use ecad_render::Mark;
use gpui::{App, Context};

use super::placing::lines_of;
use crate::{
    settings::Unit,
    workspace::{Selection, Workspace},
};

/// The same with all of every dimension that any of it is in, as its lines and its text go together.
pub(crate) fn with_whole_dimensions(board: &Board, pick: Selection) -> Selection {
    if board.dimensions.is_empty() {
        return pick;
    }
    let things = pick.things();
    let wanted: BTreeSet<u32> = things.iter().filter_map(|&i| dimension_number(board, i)).collect();
    if wanted.is_empty() {
        return pick;
    }
    let shapes = (0..board.shapes.len() as u32).map(Item::Shape);
    let all = shapes.chain((0..board.texts.len() as u32).map(Item::Text));
    let is_with = |item: &Item| dimension_number(board, *item).is_some_and(|number| wanted.contains(&number));
    Selection::of(things.into_iter().chain(all.filter(is_with)))
}

/// How many things these are, with each dimension as one.
pub(crate) fn count_of(board: &Board, things: &[Item]) -> usize {
    let numbers: Vec<u32> = things.iter().filter_map(|&i| dimension_number(board, i)).collect();
    things.len() - numbers.len() + numbers.into_iter().collect::<BTreeSet<_>>().len()
}

impl Workspace {
    /// The dimension that all of these are part of.
    pub(crate) fn dimension_of(&self, things: &[Item]) -> Option<&Dimension> {
        let board = &self.design.board;
        let number = dimension_number(board, *things.first()?)?;
        let is_one = things.iter().all(|&i| dimension_number(board, i) == Some(number));
        board.dimensions.get(&number).filter(|_| is_one)
    }

    /// The unit of dimensions that have none of their own.
    pub(super) fn dimension_unit(&self) -> DimensionUnit {
        match self.unit() {
            Unit::Mm => DimensionUnit::Millimetres,
            Unit::Mil => DimensionUnit::Mils,
        }
    }

    /// The one that the panel is about: that which is selected, or what the tool makes next.
    pub(super) fn dimension_shown(&self) -> Option<Dimension> {
        if self.selection == Selection::Nothing {
            return self.next_dimension().filter(|_| self.tool == "dim");
        }
        self.dimension_of(&self.selection.things()).cloned()
    }

    /// Changes the dimension that these are part of, or with nothing the next one. Says why when it cannot be.
    pub(super) fn change_dimension(
        &mut self,
        of: &[Item],
        change: impl FnOnce(&mut Dimension),
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(&item) = of.first() else {
            if let Some(mut next) = self.next_dimension() {
                change(&mut next);
                let own = self.dimension_unit();
                self.choose_outline(cx, |choices| choices.dimension.follow(&next, own));
            }
            return Ok(());
        };
        let Some(mut to) = self.dimension_of(of).cloned() else {
            return Ok(());
        };
        change(&mut to);
        let command = self.dimension_command(item, to);
        command
            .on(self.editing.history().board())
            .map_err(|why| why.to_string())?;
        self.edit(&command, cx);
        Ok(())
    }

    /// What the text of a dimension says between its prefix and suffix: what is measured, or the words in its place.
    /// `None` for any other item.
    pub(crate) fn dimension_said(&self, item: Item) -> Option<String> {
        let dimension = self.dimension_of(&[item])?;
        let said = dimension.value.said.as_ref().map(|said| said.to_string());
        Some(said.unwrap_or_else(|| number(dimension, self.dimension_unit())))
    }

    /// Has a dimension say something else than what it measures. False when it cannot be.
    pub(crate) fn say_on_dimension(&mut self, item: Item, words: &str, cx: &mut Context<Self>) -> bool {
        let done = self.change_dimension(&[item], |to| to.value.said = Some(words.into()), cx);
        done.map_err(|why| self.flash(why, cx)).is_ok()
    }

    /// Changes what the panel is about, or says why it cannot be.
    pub(crate) fn change_shown(&mut self, change: impl FnOnce(&mut Dimension), cx: &mut Context<Self>) {
        if let Err(why) = self.change_dimension(&self.selection.things(), change, cx) {
            self.flash(why, cx);
        }
    }

    /// What `item` is part of becomes this, with its text worked out.
    fn dimension_command(&self, item: Item, mut to: Dimension) -> Command {
        settle(&mut to, self.dimension_unit());
        let (of, to) = (Some(item), Box::new(to));
        Command::Dimension { of, to }
    }

    /// Where a grip lands that is dragged to a place.
    pub(crate) fn dimension_grip_landing(&self, item: Item, grip: Grip, at: Point, cx: &App) -> Point {
        let kind = self.dimension_of(&[item]).map(|d| (d.kind, d.start));
        match (grip, kind) {
            (Grip::End, Some((DimensionKind::Radial { .. }, centre))) => self.on_circle(centre, at, cx),
            (Grip::Start, _) | (Grip::End, Some((DimensionKind::Aligned | DimensionKind::Orthogonal { .. }, _))) => {
                self.anchor_at(at, cx).unwrap_or(self.on_grid(at))
            }
            _ => self.on_grid(at),
        }
    }

    /// Takes a grip of a dimension somewhere, and gives the lines that would make too.
    pub(crate) fn drag_dimension(&self, item: Item, grip: Grip, to: Point) -> Option<(Command, Vec<Mark>)> {
        let mut dragged = self.dimension_of(&[item])?.clone();
        drag(&mut dragged, grip, to);
        settle(&mut dragged, self.dimension_unit());
        let marks = lines_of(&dragged);
        Some((self.dimension_command(item, dragged), marks))
    }
}
