//! The popover that makes a block of what is selected on a sheet, with the layout of its parts if they are on the
//! board.

use std::{collections::HashSet, sync::Arc};

use ecad_blocks::{About, Laid, NewBlock, NotSaved, save_block, with_copper, wrong_name};
use ecad_edit::{Item, schematic::SheetItem};
use ecad_kicad::LoadedBoard;
use ecad_model::{Board, Schematic};
use ecad_nets::{Item as Drawn, Page};
use ecad_parts::Listing;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    background::in_background,
    editing::in_words,
    overlays::Popover,
    widgets::{field, heading, main_button, tick},
    workspace::Workspace,
};

/// What will become a block, as it was when the popover opened.
pub(super) struct Saving {
    schematic: Schematic,
    instance: usize,
    items: Vec<SheetItem>,
    layout: Option<Layout>,
    with_layout: bool,
    /// The name of a block that is there already, which saving again replaces.
    taken: Option<String>,
    /// Why it can't be saved, in words for the user.
    refused: Option<String>,
    /// KiCad doesn't list the user's blocks yet, and could.
    can_tell_kicad: bool,
    tells_kicad: bool,
    is_working: bool,
}

/// The parts of the block on the board, with what goes along.
#[derive(Clone)]
struct Layout {
    loaded: Arc<LoadedBoard>,
    board: Board,
    items: Vec<Item>,
}

impl Workspace {
    pub(crate) fn ask_to_save_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(own) = self.parts.places.own.clone() else {
            return self.flash("No folder for your blocks on this computer.", cx);
        };
        let items = self.chosen_on_sheets();
        if items
            .iter()
            .any(|i| matches!(i.item, Drawn::Sheet(_) | Drawn::SheetPin(..)))
        {
            return self.flash("Child sheets can't go in a block. Leave them out of the selection.", cx);
        }
        let schematic = self.drafting.history().schematic().clone();
        let layout = self.layout_of(&schematic, &items);
        self.blocks.saving = Some(Saving {
            instance: self.sheet,
            with_layout: layout.is_some(),
            schematic,
            items,
            layout,
            taken: None,
            refused: None,
            can_tell_kicad: own.listing_of_blocks(&self.parts.places.folders) == Listing::Missing,
            tells_kicad: false,
            is_working: false,
        });
        self.open_popover(Popover::SaveBlock, None, window, cx);
        for input in [&self.inputs.block_about, &self.inputs.block_name] {
            input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
        }
    }

    /// Where the selected symbols are on the board, with their tracks. `None` when there are none of them.
    fn layout_of(&self, schematic: &Schematic, items: &[SheetItem]) -> Option<Layout> {
        let loaded = self.design.file.as_ref()?.loaded().clone();
        let page = Page::new(schematic, self.sheet)?;
        let symbol = |item: &SheetItem| match item.item {
            Drawn::Symbol(n) => page.sheet().symbols.get(n as usize),
            _ => None,
        };
        let symbols = items.iter().filter_map(symbol);
        let names: HashSet<&str> = symbols.map(|symbol| page.reference(symbol)).collect();
        let board = self.editing.history().board().clone();
        let parts = (0..).zip(&*board.footprints);
        let parts = parts.filter(|(_, part)| names.contains(part.reference()));
        let parts: Vec<u32> = parts.map(|(n, _)| n).collect();
        let items = (!parts.is_empty()).then(|| with_copper(&board, &parts))?;
        Some(Layout { loaded, board, items })
    }

    pub(crate) fn save_block_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let Some(saving) = &self.blocks.saving else {
            return vec![];
        };
        let note = |words: SharedString| {
            let note = div().mt(px(8.)).text_size(px(12.)).line_height(px(17.));
            note.text_color(theme.ink3).child(words)
        };
        let mut out = vec![
            heading("Save as a block").into_any_element(),
            field(&self.inputs.block_name, &theme, window, cx)
                .debug_selector(|| "block name".into())
                .into_any_element(),
            field(&self.inputs.block_about, &theme, window, cx)
                .mt(px(6.))
                .debug_selector(|| "block description".into())
                .into_any_element(),
        ];
        let row = |tick: AnyElement| div().mt(px(8.)).flex().child(tick).into_any_element();
        out.push(match &saving.layout {
            Some(layout) => {
                let on_layout = cx.listener(|this, _, _, cx| {
                    if let Some(saving) = &mut this.blocks.saving {
                        saving.with_layout = !saving.with_layout;
                    }
                    cx.notify();
                });
                let name = format!("With layout: {}", layout.in_words());
                let tick = tick("blocklayout", name, saving.with_layout, &theme);
                row(tick
                    .debug_selector(|| "with layout".into())
                    .on_click(on_layout)
                    .into_any_element())
            }
            None => note("None of these parts are on the board, so there's no layout.".into()).into_any_element(),
        });
        if saving.can_tell_kicad {
            let on_kicad = cx.listener(|this, _, _, cx| {
                if let Some(saving) = &mut this.blocks.saving {
                    saving.tells_kicad = !saving.tells_kicad;
                }
                cx.notify();
            });
            let tick = tick("blockkicad", "List my blocks in KiCad too", saving.tells_kicad, &theme);
            let tick = tick.debug_selector(|| "tell kicad".into()).on_click(on_kicad);
            out.push(row(tick.into_any_element()));
        }
        let name = self.inputs.block_name.read(cx).value().trim().to_owned();
        let replaces = saving.taken.as_ref() == Some(&name);
        if replaces {
            let words = format!("My blocks already has {name}.");
            out.push(note(words.into()).text_color(theme.err).into_any_element());
        } else if let Some(why) = &saving.refused {
            out.push(note(why.clone().into()).text_color(theme.err).into_any_element());
        }
        let word = if replaces { "Replace it" } else { "Save block" };
        let save = main_button("keepblock", word, &theme).debug_selector(|| "keepblock".into());
        let save = save
            .when(saving.is_working, |save| save.opacity(0.5))
            .on_click(cx.listener(|this, _, window, cx| this.save_block(window, cx)));
        out.push(div().mt(px(12.)).flex().child(save).into_any_element());
        out
    }

    /// Saves the block under the name in the popover. One with that name is only replaced after saying so.
    pub(crate) fn save_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = |input: &gpui::Entity<gpui_base::input::InputState>| input.read(cx).value().trim().to_owned();
        let (name, description) = (typed(&self.inputs.block_name), typed(&self.inputs.block_about));
        let places = self.parts.places.clone();
        let (Some(saving), Some(own)) = (&mut self.blocks.saving, places.own) else {
            return;
        };
        if saving.is_working {
            return;
        }
        saving.refused = wrong_name(&name).map(str::to_owned);
        cx.notify();
        if saving.refused.is_some() {
            return;
        }
        saving.is_working = true;
        let (schematic, instance, items) = (saving.schematic.clone(), saving.instance, saving.items.clone());
        let layout = saving.layout.clone().filter(|_| saving.with_layout);
        let (replaces, tells_kicad) = (saving.taken.as_ref() == Some(&name), saving.tells_kicad);
        let asked = name.clone();
        let work = move || {
            let new = NewBlock {
                name: &name,
                about: About {
                    description,
                    ..About::default()
                },
                schematic: &schematic,
                instance,
                items: &items,
                layout: layout.as_ref().map(|layout| Laid {
                    loaded: &layout.loaded,
                    board: &layout.board,
                    items: &layout.items,
                }),
            };
            save_block(&own.blocks, &new, replaces)?;
            // The block is there, whatever comes of this.
            Ok::<_, NotSaved>(tells_kicad.then(|| own.list_blocks_in_kicad(&places.folders)))
        };
        let saved = in_background(work, cx);
        cx.spawn_in(window, async move |this, cx| {
            let saved = saved
                .await
                .unwrap_or_else(|| Err(NotSaved::Failed("Couldn't save the block.".into())));
            this.update_in(cx, |this, window, cx| this.block_saved(asked, saved, window, cx))
        })
        .detach_and_log_err(cx);
    }

    fn block_saved(
        &mut self,
        name: String,
        saved: Result<Option<Result<Vec<std::path::PathBuf>, String>>, NotSaved>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let told = match saved {
            Ok(told) => told,
            Err(why) => {
                if let Some(saving) = &mut self.blocks.saving {
                    saving.is_working = false;
                    match why {
                        NotSaved::Taken => saving.taken = Some(name),
                        NotSaved::Failed(why) => saving.refused = Some(why),
                    }
                }
                return cx.notify();
            }
        };
        self.blocks.saving = None;
        self.close_overlay(window, cx);
        let more = match told {
            Some(Err(why)) => format!(" KiCad doesn't list it: {why}"),
            Some(Ok(_)) => " KiCad lists it once it restarts.".to_owned(),
            None => String::new(),
        };
        self.flash(format!("Saved {name} to My blocks.{more}"), cx);
    }
}

impl Layout {
    fn in_words(&self) -> String {
        let is_part = |item: &&Item| matches!(item, Item::Footprint(_));
        in_words(self.items.iter().filter(is_part).count(), &self.items)
    }
}
