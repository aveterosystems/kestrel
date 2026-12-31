//! Marking up the silkscreen: placing references, and writing what connectors, pins, buttons, lights and the board are
//! for. What that means is up to `ecad_actions`; this holds what is chosen for it, and `popover` shows it.

mod popover;

use std::collections::{BTreeMap, BTreeSet};

use ecad_actions::{Action, Lettering, OnSide, References, TextKind, Wording, wordings};
use ecad_edit::Item;
use ecad_model::{MM, Nm};
use gpui::{Context, Entity, Window};
use gpui_base::input::InputState;

use crate::{background::in_background, overlays::Popover, workspace::Workspace};

/// The bounds of the height of letters, as the action has them.
const HEIGHTS: std::ops::RangeInclusive<Nm> = MM / 2..=5 * MM;
/// How a new line is typed in a box that has only one.
const NEW_LINE: &str = " / ";

/// What is chosen for marking up the silkscreen.
pub(crate) struct Silkscreen {
    pub references: References,
    pub kinds: Vec<TextKind>,
    /// Of letters at pins. Without one what is there keeps its height.
    pub height: Option<Nm>,
    pub side: OnSide,
    /// Only what the selected parts need.
    pub selected_only: bool,
    /// What it says now or would say, once that is known.
    wordings: Vec<Wording>,
    /// What was typed instead, by name.
    typed: BTreeMap<String, String>,
    boxes: BTreeMap<String, Entity<InputState>>,
}

impl Default for Silkscreen {
    fn default() -> Self {
        Self {
            references: References::default(),
            kinds: TextKind::ALL.to_vec(),
            height: None,
            side: OnSide::default(),
            selected_only: false,
            wordings: Vec::new(),
            typed: BTreeMap::new(),
            boxes: BTreeMap::new(),
        }
    }
}

impl Silkscreen {
    pub(crate) fn set_height(&mut self, height: Nm) -> Result<(), &'static str> {
        if !HEIGHTS.contains(&height) {
            return Err("The text height must be 0.5 to 5 mm.");
        }
        self.height = Some(height);
        Ok(())
    }

    /// The names and words of the texts besides the board's name.
    #[cfg(test)]
    pub(crate) fn texts(&self) -> impl Iterator<Item = (&str, &str)> {
        let texts = self.wordings.iter().filter(|wording| wording.kind != TextKind::Board);
        texts.map(|wording| (&*wording.name, &*wording.says))
    }
}

impl Workspace {
    /// Shows the references of the selected parts at clear places, or of all when no part is selected.
    pub(crate) fn place_names(&mut self, cx: &mut Context<Self>) {
        let parts = self.parts_with_names();
        let lettering = Lettering {
            parts: (!parts.is_empty()).then_some(parts),
            references: References::Shown,
            kinds: Vec::new(),
            ..Lettering::default()
        };
        self.act(Action::PlaceNames(Box::new(lettering)), cx);
    }

    fn parts_with_names(&self) -> Vec<u32> {
        let part = |item: &Item| match item {
            Item::Footprint(part) | Item::Property(part, _) => Some(*part),
            _ => None,
        };
        let parts: BTreeSet<u32> = self.selection.things().iter().filter_map(part).collect();
        parts.into_iter().collect()
    }

    /// Works out what the silkscreen has to say, and opens the choices for it.
    pub(crate) fn ask_to_mark_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_act() {
            return self.flash(why, cx);
        }
        let (board, schematic) = (self.editing.history().board().clone(), self.design.schematic.clone());
        let found = in_background(move || wordings(&board, &schematic), cx);
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await.unwrap_or_default();
            // The window may be gone by now.
            let _ = this.update_in(cx, |this, window, cx| {
                let selected_only = !this.parts_with_names().is_empty();
                let silkscreen = &mut this.silkscreen;
                silkscreen.wordings = found;
                silkscreen.selected_only = selected_only;
                silkscreen.typed.clear();
                silkscreen.boxes.clear();
                this.open_popover(Popover::Silkscreen, None, window, cx);
            });
        })
        .detach();
    }

    /// Writes what is chosen, with the words that were typed.
    fn mark_up(&mut self, cx: &mut Context<Self>) {
        let parts = self.parts_with_names();
        let chosen = &self.silkscreen;
        // What was typed for a kind or a part that isn't chosen any more isn't wanted.
        let shown = self.wordings_shown();
        let typed = chosen
            .typed
            .iter()
            .filter(|(name, _)| shown.iter().any(|wording| wording.name == **name));
        let words = |(name, words): (&String, &String)| (name.clone(), words.replace(NEW_LINE, "\n"));
        let lettering = Lettering {
            parts: chosen.selected_only.then_some(parts),
            references: chosen.references,
            kinds: chosen.kinds.clone(),
            height: chosen.height,
            side: chosen.side,
            texts: typed.map(words).collect(),
        };
        self.act(Action::PlaceNames(Box::new(lettering)), cx);
    }

    /// The texts that what is chosen is about.
    fn wordings_shown(&self) -> Vec<Wording> {
        let parts = self.parts_with_names();
        let selected: BTreeSet<&str> = parts
            .iter()
            .filter_map(|&part| self.design.board.footprints.get(part as usize))
            .map(|part| part.reference())
            .collect();
        let chosen = &self.silkscreen;
        let is_shown = |wording: &&Wording| {
            let part = wording.name.split(['.', ' ']).next().unwrap_or_default();
            chosen.kinds.contains(&wording.kind) && (!chosen.selected_only || selected.contains(part))
        };
        chosen.wordings.iter().filter(is_shown).cloned().collect()
    }
}
