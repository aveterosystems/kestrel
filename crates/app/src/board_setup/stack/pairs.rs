//! Adding and removing copper layers. They come and go two at a time, as far from either side of the board.

use ecad_edit::{Error, Relayered, add_layers, remove_layers};
use ecad_model::{Board, LayerId, StackKind};
use gpui::{Context, Div, InteractiveElement, ParentElement, Styled, div, px};

use crate::{
    editing::relayer::{ADD_LAYERS, REMOVE_LAYERS},
    overlays::{MenuLine, OverlayContent},
    widgets::{button, opens},
    workspace::Workspace,
};

type Lines = Vec<Option<MenuLine>>;

impl Workspace {
    pub(super) fn pair_buttons(&self, cx: &mut Context<Self>) -> Div {
        let one = |name: &'static str, lines: fn(&Self) -> Lines, cx: &mut Context<Self>| {
            let button = button(name, name, &self.theme).debug_selector(move || name.into());
            opens(button, cx, move |this, at, window, cx| {
                let lines = lines(this);
                this.open_overlay(OverlayContent::Menu(lines, None), at, window, cx);
            })
        };
        div()
            .flex()
            .flex_none()
            .gap(px(8.))
            .child(one("Add layers", Self::lines_to_add, cx))
            .child(one("Remove layers", Self::lines_to_remove, cx))
    }

    /// Everything that can be done to the layers beside or at the sheet that is picked.
    pub(super) fn lines_of_pairs(&self) -> Lines {
        let mut lines = vec![Some(MenuLine::head("Add layers"))];
        lines.extend(self.lines_to_add());
        lines.extend([None, Some(MenuLine::head("Remove layers"))]);
        lines.extend(self.lines_to_remove());
        lines
    }

    /// The places for two more layers that are next to the sheet that is picked.
    fn lines_to_add(&self) -> Lines {
        let board = &self.design.board;
        let mut lines = vec![];
        let mut known: Vec<Relayered> = vec![];
        for (beside, is_below) in places(board, self.stack_page.chosen) {
            // Next to the middle both places are for the same two layers.
            let Ok(plan) = add_layers(board, beside, is_below).inspect_err(|why| {
                lines.push(Some(refused(why)));
            }) else {
                continue;
            };
            if known.contains(&plan) {
                continue;
            }
            known.push(plan);
            let (here, there) = if is_below {
                ("Below", "above")
            } else {
                ("Above", "below")
            };
            let other = board.opposite(beside);
            let words = format!("{here} {} and {there} {}", name(board, beside), name(board, other));
            let line = MenuLine::new(words, move |this, _, cx| {
                let plan = add_layers(&this.design.board, beside, is_below);
                this.change_layers(plan, ADD_LAYERS, cx);
            });
            lines.push(Some(line));
        }
        lines
    }

    /// The layer that is picked with the opposite one, and what goes with them.
    fn lines_to_remove(&self) -> Lines {
        let board = &self.design.board;
        let sheet = board.stackup.get(self.stack_page.chosen);
        let Some(StackKind::Copper(layer)) = sheet.map(|sheet| sheet.kind) else {
            return vec![Some(MenuLine::cannot("Pick an inner copper layer first."))];
        };
        if let Err(why) = remove_layers(board, layer) {
            return vec![Some(refused(&why))];
        }
        let other = board.opposite(layer);
        let mut both = [layer, other];
        both.sort_unstable();
        let names = both.map(|layer| name(board, layer));
        let words = format!("{} and {}, {}", names[0], names[1], what_goes(board, both));
        let line = MenuLine::new(words, move |this, _, cx| {
            let plan = remove_layers(&this.design.board, layer);
            this.change_layers(plan, REMOVE_LAYERS, cx);
        });
        vec![Some(line)]
    }

    fn change_layers(&mut self, plan: Result<Relayered, Error>, name: &'static str, cx: &mut Context<Self>) {
        match plan {
            Ok(plan) => self.relayer(plan, name, cx),
            Err(why) => self.flash(why.to_string(), cx),
        }
    }
}

fn refused(why: &Error) -> MenuLine {
    MenuLine::cannot(why.to_string())
}

fn name(board: &Board, layer: LayerId) -> &str {
    board.layers.get(usize::from(layer.0)).map_or("", |layer| &layer.name)
}

/// Where copper can be added next to a sheet: right above or below the copper that is given.
fn places(board: &Board, sheet: usize) -> Vec<(LayerId, bool)> {
    let copper = |kind| match kind {
        StackKind::Copper(layer) => Some(layer),
        _ => None,
    };
    let (above, below) = board.stackup.split_at(sheet.min(board.stackup.len()));
    let above = above.iter().rev().find_map(|sheet| copper(sheet.kind));
    let below = below.iter().find_map(|sheet| copper(sheet.kind));
    let last = board.copper().last();
    match board.stackup.get(sheet).and_then(|sheet| copper(sheet.kind)) {
        Some(layer) => [(layer, false), (layer, true)]
            .into_iter()
            .filter(|&(layer, is_below)| if is_below { Some(layer) != last } else { layer.0 > 0 })
            .collect(),
        None => {
            let under = above.filter(|layer| Some(*layer) != last).map(|layer| (layer, true));
            let over = below.filter(|layer| layer.0 > 0).map(|layer| (layer, false));
            // The mask lies outside the copper, so the next place is on the other side of that.
            let outside = match (above, below) {
                (None, Some(first)) => Some((first, true)),
                (Some(last), None) => Some((last, false)),
                _ => None,
            };
            under.into_iter().chain(over).chain(outside).collect()
        }
    }
}

/// What is on these layers, in words.
fn what_goes(board: &Board, layers: [LayerId; 2]) -> String {
    let tracks = board.tracks.iter().filter(|t| layers.contains(&t.layer)).count();
    let areas = board.zones.iter().filter(|z| z.keepout.is_none());
    let areas = areas.filter(|z| layers.iter().any(|l| z.layers.contains(*l))).count();
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let (tracks, areas) = (
        (tracks > 0).then(|| count(tracks, "track")),
        (areas > 0).then(|| format!("the copper of {}", count(areas, "area"))),
    );
    match (tracks, areas) {
        (Some(tracks), Some(areas)) => format!("with {tracks} and {areas}"),
        (Some(one), None) | (None, Some(one)) => format!("with {one}"),
        (None, None) => "which have no tracks or areas".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_beside_the_sheet_that_is_picked() {
        let board = crate::example::design().board;
        let at = |kind| board.stackup.iter().position(|s| s.kind == kind).unwrap();
        let (top, second) = (at(StackKind::Copper(LayerId(0))), at(StackKind::Copper(LayerId(1))));
        let (first, next) = (LayerId(0), LayerId(1));
        assert_eq!(places(&board, top), [(first, true)], "never on the outside");
        assert_eq!(places(&board, top + 1), [(first, true), (next, false)]);
        assert_eq!(places(&board, second), [(next, false), (next, true)]);
        assert_eq!(places(&board, 0), [(first, true)], "from the mask inwards");
        let last = board.copper().last().unwrap();
        assert_eq!(places(&board, board.stackup.len() - 1), [(last, false)]);
        assert_eq!(places(&Board::default(), 3), []);
    }

    #[test]
    fn what_goes_with_a_layer_is_counted() {
        let mut board = crate::example::design().board;
        let track = board.tracks[0];
        let both = [LayerId(1), LayerId(6)];
        std::sync::Arc::make_mut(&mut board.zones).clear();
        let on = |layer: u8| ecad_model::Track {
            layer: LayerId(layer),
            ..track
        };
        board.tracks = std::sync::Arc::new(vec![on(0)]);
        assert_eq!(what_goes(&board, both), "which have no tracks or areas");
        board.tracks = std::sync::Arc::new(vec![on(0), on(1), on(6)]);
        assert_eq!(what_goes(&board, both), "with 2 tracks");
    }
}
