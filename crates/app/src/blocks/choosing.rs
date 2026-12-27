//! The popover with the blocks there are: those of the user, those KiCad lists and those of the project. The one that
//! is chosen follows the pointer on the sheet, or gives its layout to parts of the board that are joined as its own.

use std::sync::Arc;

use ecad_blocks::{BlockEntry, Content, list_blocks};
use ecad_kicad::{LibraryKind, listed_libraries};
use ecad_parts::OwnLibrary;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    background::in_background,
    overlays::Popover,
    widgets::{field, heading, press},
    workspace::Workspace,
};

/// The blocks to choose from.
pub(super) struct Choosing {
    blocks: Vec<BlockEntry>,
    /// Whether it is their layout that is wanted.
    for_layout: bool,
}

/// With fewer than this many, all are seen at once and there is nothing to search.
const MANY: usize = 7;

impl Workspace {
    /// Why no parts can be laid out like a block now, in words for the user.
    pub(crate) fn why_not_from_block(&self) -> Option<String> {
        if !self.design.has_board {
            return Some("No board open.".into());
        }
        self.why_locked().map(Into::into)
    }

    /// Opens the popover with the blocks that can be placed on a sheet, or that have a layout.
    pub(crate) fn list_the_blocks(&mut self, for_layout: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (places, project) = (self.parts.places.clone(), self.design.library.project.clone());
        let work = move || {
            let mut libraries = listed_libraries(&project, &places.folders, LibraryKind::Blocks);
            if let Some(own) = places.own.map(|own| own.listed_blocks()) {
                // KiCad may list it as well.
                libraries.retain(|library| library.path != own.path);
                libraries.push(own);
            }
            let mut blocks = list_blocks(&libraries);
            blocks.retain(|block| {
                if for_layout {
                    block.has_layout
                } else {
                    block.has_circuit
                }
            });
            blocks
        };
        let found = in_background(work, cx);
        cx.spawn_in(window, async move |this, cx| {
            let blocks = found.await.unwrap_or_default();
            this.update_in(cx, |this, window, cx| {
                if blocks.is_empty() {
                    let what = if for_layout { "blocks with a layout" } else { "blocks" };
                    let words = format!("No {what} yet. Select part of a schematic and choose Save as a block.");
                    return this.flash(words, cx);
                }
                let has_many = blocks.len() >= MANY;
                this.blocks.choosing = Some(Choosing { blocks, for_layout });
                this.open_popover(Popover::Blocks, None, window, cx);
                this.inputs.block_find.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    if has_many {
                        input.focus(window, cx);
                    }
                });
            })
        })
        .detach_and_log_err(cx);
    }

    pub(crate) fn blocks_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let Some(choosing) = &self.blocks.choosing else {
            return vec![];
        };
        let title = if choosing.for_layout {
            "Lay out from a block"
        } else {
            "Place a block"
        };
        let mut out = vec![heading(title).into_any_element()];
        if choosing.blocks.len() >= MANY {
            out.push(field(&self.inputs.block_find, &theme, window, cx).into_any_element());
        }
        let asked = self.inputs.block_find.read(cx).value().to_lowercase();
        let found = found(&choosing.blocks, &asked);
        if found.is_empty() {
            let none = div().mt(px(8.)).text_color(theme.ink3).child("No block matches.");
            out.push(none.into_any_element());
        }
        let over = theme.raised;
        for n in found {
            let block = &choosing.blocks[n];
            let mut words = vec![];
            words.extend(Some(block.about.description.clone()).filter(|words| !words.is_empty()));
            words.extend((*block.library != *OwnLibrary::BLOCKS).then(|| block.library.to_string()));
            words.extend((!choosing.for_layout && block.has_layout).then(|| "with layout".to_owned()));
            let small = (!words.is_empty()).then(|| {
                let small = div().w_full().truncate().text_size(px(12.)).text_color(theme.ink3);
                small.child(words.join(" · "))
            });
            let row = press(("block", n), block.name.clone(), &theme)
                .debug_selector(|| format!("block {}", block.name))
                .w_full()
                .min_w_0()
                .mt(px(4.))
                .px(px(9.))
                .py(px(5.))
                .rounded(px(8.))
                .hover(move |row| row.bg(over))
                .flex_col()
                .items_start()
                .child(div().w_full().truncate().child(block.name.clone()))
                .children(small)
                .on_click(cx.listener(move |this, _, window, cx| this.take_block(n, window, cx)));
            out.push(row.into_any_element());
        }
        out
    }

    /// Takes the first block that the search leaves.
    pub(crate) fn take_first_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = self.inputs.block_find.read(cx).value().to_lowercase();
        let blocks = self.blocks.choosing.as_ref().map(|choosing| &choosing.blocks);
        if let Some(first) = blocks.and_then(|blocks| found(blocks, &asked).first().copied()) {
            self.take_block(first, window, cx);
        }
    }

    /// Reads a block, and then places it or offers its layout.
    fn take_block(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay(window, cx);
        let Some(choosing) = self.blocks.choosing.take() else {
            return;
        };
        let (for_layout, edition) = (choosing.for_layout, self.edition);
        let Some(block) = choosing.blocks.into_iter().nth(n) else {
            return;
        };
        let name = block.name.clone();
        let read = in_background(move || block.read(), cx);
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await.unwrap_or_else(|| Err(format!("Couldn't read {name}.")));
            this.update_in(cx, |this, window, cx| {
                if this.edition != edition {
                    return;
                }
                match read {
                    Ok(content) if for_layout => this.lay_out_from(&name, content, window, cx),
                    Ok(content) => this.carry_block(&name, content, cx),
                    Err(why) => this.flash(why, cx),
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn lay_out_from(&mut self, name: &str, content: Content, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_from_block() {
            return self.flash(why, cx);
        }
        let Some(layout) = content.layout else {
            return self.flash(format!("The layout of {name} has no parts."), cx);
        };
        self.offer_layout(format!("Lay out from {name}").into(), layout, window, cx);
    }

    /// Has the circuit follow the pointer until it is placed.
    fn carry_block(&mut self, name: &str, content: Content, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not("placeblock") {
            return self.flash(why, cx);
        }
        let Some(circuit) = content.circuit else {
            return self.flash(format!("{name} has no circuit."), cx);
        };
        self.put_back(cx);
        self.paste_from(Arc::new(circuit), cx);
        if content.layout.is_some() && self.design.has_board {
            let update = self.keys.text("update");
            let words = format!("After placing it, update the board ({update}) and choose Lay out from a block.");
            self.flash(words, cx);
        }
    }
}

/// The blocks that have all the words that were asked for.
fn found(blocks: &[BlockEntry], asked: &str) -> Vec<usize> {
    let has_all = |block: &BlockEntry| {
        let about = &block.about;
        let all = format!(
            "{} {} {} {}",
            block.name, about.description, about.keywords, block.library
        );
        let all = all.to_lowercase();
        asked.split_whitespace().all(|word| all.contains(word))
    };
    (0..blocks.len()).filter(|&n| has_all(&blocks[n])).collect()
}
