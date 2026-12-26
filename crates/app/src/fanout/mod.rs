//! Fanning out the selected part: a short track and a via for each pad with a net, and, if asked, ways out from
//! under it on other layers. What that means is up to `ecad_route`; this asks for it away from the interface and
//! lands it as one step.
//!
//! - `popover`: the choices, which open from the command
//! - `summary`: what became of the pads, in words

mod popover;

pub(crate) use popover::span_name;
mod summary;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use ecad_model::{Board, LayerId, LayerSet, ViaSpan};
use ecad_route::fanout::Fanout;
use ecad_route::{Direction, FanoutOptions, Pattern, World, fan_out};
use ecad_rules::Rules;
use gpui::{AppContext, Context, Entity, Task, Window};
use gpui_base::input::InputState;

use crate::{
    checks::strokes_of,
    overlays::Popover,
    workspace::{Selection, Workspace},
};

/// What is chosen for the next fanout, and the work while it runs.
#[derive(Default)]
pub(crate) struct Fanning {
    pub choices: FanoutChoices,
    /// The box for the numbers of the pads to fan out alone.
    pads: Option<Entity<InputState>>,
    work: Option<Task<()>>,
}

/// How to fan out. It stays for the next part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FanoutChoices {
    pub direction: Direction,
    pub pattern: Pattern,
    /// Which of [`spans`] the vias are.
    pub span: usize,
    /// The smallest via the rules allow, as a BGA needs, rather than the one they prefer.
    pub smallest: bool,
    /// Where to carry the nets out from under the part. None for no escape, as KiCad and Altium start.
    pub escape: LayerSet,
}

impl Default for FanoutChoices {
    fn default() -> Self {
        Self {
            direction: Direction::Outward,
            pattern: Pattern::DogBone,
            span: 0,
            smallest: true,
            escape: LayerSet(0),
        }
    }
}

/// The vias a fanout can use: through the board first, then the other spans of the stack.
pub(crate) fn spans(board: &Board) -> Vec<ViaSpan> {
    let mut spans: Vec<ViaSpan> = board.through_span().into_iter().collect();
    for span in board.spans.iter() {
        if !spans.contains(span) {
            spans.push(*span);
        }
    }
    spans
}

impl Workspace {
    /// Opens the choices for fanning out the selected part.
    pub(crate) fn ask_to_fan_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fanning.work.is_some() {
            return self.flash("A part is being fanned out already.", cx);
        }
        self.open_popover(Popover::Fanout, None, window, cx);
    }

    /// Why the selected part cannot be fanned out now.
    pub(crate) fn why_not_fan_out(&self) -> Option<String> {
        match &self.selection {
            Selection::Parts(parts) if parts.len() == 1 => None,
            Selection::Parts(_) => Some("Select one part only.".into()),
            _ => Some("Select a part on the board first.".into()),
        }
    }

    /// Fans out the selected part as chosen, away from the interface.
    fn fan_out_selected(&mut self, cx: &mut Context<Self>) {
        let Selection::Parts(parts) = &self.selection else {
            return;
        };
        let Some(&part) = parts.first() else { return };
        let Ok(settings) = self.design.demands.board.clone() else {
            return self.flash("The rules of this board could not be read.", cx);
        };
        let board = self.editing.history().board().clone();
        let options = self.fanout_options(&board, cx);
        let (revision, ready) = (self.editing.revision, self.ready_world(cx));
        let reference = board.footprints.get(part).map_or("", |f| f.reference()).to_owned();
        let work = move || {
            let world =
                ready.unwrap_or_else(|| Arc::new(World::new(Arc::new(Rules::new(&board, &settings, strokes_of)))));
            fan_out(&world, part, &options)
        };
        // A fault in this must not take down the board that is open.
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        self.flash(format!("Fanning out {reference}…"), cx);
        self.fanning.work = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.fanning.work = None;
                match made {
                    Ok(Ok(fanout)) => this.land_fanout(fanout, revision, &reference, cx),
                    Ok(Err(why)) => this.flash(why.to_string(), cx),
                    Err(_) => this.flash("There is a fault in this program. Nothing was fanned out.", cx),
                }
            });
        }));
    }

    fn land_fanout(&mut self, fanout: Fanout, revision: u64, reference: &str, cx: &mut Context<Self>) {
        if self.editing.revision != revision {
            return self.flash("The board changed while it was fanned out. Try again.", cx);
        }
        if let Some(command) = fanout.command() {
            self.edit(&command, cx);
        }
        self.flash(summary::of(&fanout, reference), cx);
    }

    fn fanout_options(&self, board: &Board, cx: &mut Context<Self>) -> FanoutOptions {
        let chosen = self.fanning.choices;
        let spans = spans(board);
        let via = spans.get(chosen.span).or(spans.first()).copied();
        let words = self.fanning.pads.as_ref().map(|pads| pads.read(cx).value().to_string());
        let escape: Vec<LayerId> = self
            .design
            .facts
            .copper
            .iter()
            .copied()
            .filter(|&l| chosen.escape.contains(l))
            .collect();
        FanoutOptions {
            pads: words.as_deref().map(pad_numbers).unwrap_or_default(),
            direction: chosen.direction,
            pattern: chosen.pattern,
            via: via.unwrap_or(ViaSpan {
                layers: (LayerId(0), LayerId(0)),
                is_micro: false,
            }),
            size: chosen.smallest.then_some((0, 0)),
            escape,
        }
    }
}

/// Pad numbers as typed, apart by spaces or commas.
fn pad_numbers(words: &str) -> Vec<Arc<str>> {
    words
        .split([' ', ','])
        .filter(|word| !word.is_empty())
        .map(Arc::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_numbers_are_split_by_spaces_and_commas() {
        let numbers = pad_numbers(" A1, B2  C3,");
        assert_eq!(numbers, vec![Arc::from("A1"), Arc::from("B2"), Arc::from("C3")]);
        assert!(pad_numbers("  ").is_empty());
    }
}
