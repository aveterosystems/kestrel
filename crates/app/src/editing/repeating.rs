//! Laying parts out as the selected ones are, or as a block is. Which parts those are is found first and chosen in a
//! popover. They are then laid out where their main parts are, or follow the pointer one set after the other.

use std::sync::Arc;

use ecad_edit::{Block, Command, Item, Twin};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::placing::ToPlace;
use crate::{
    background::in_background,
    checks::standing::counted,
    overlays::Popover,
    widgets::{button, heading, main_button, tick},
    workspace::Workspace,
};

/// How many parts of a set are named.
const NAMED: usize = 3;

/// A layout that is to be repeated, and the parts it can be repeated for.
pub(super) struct Repeating {
    title: SharedString,
    block: Arc<Block>,
    offers: Vec<Offer>,
    /// The state of the board that all of this is about.
    version: u64,
}

struct Offer {
    twin: Twin,
    name: SharedString,
    has_tracks: bool,
    on: bool,
}

impl Workspace {
    /// Looks for parts that are joined as the selected ones are, and opens the popover to choose from them.
    pub(crate) fn ask_to_repeat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.selected_on_board();
        self.put_back(cx);
        self.show_flat_board(cx);
        self.on_sheet = false;
        let Some(block) = Block::new(self.editing.history.board(), &items) else {
            return self.flash("Select parts first.", cx);
        };
        self.offer_layout("Repeat this layout".into(), block.into(), window, cx);
    }

    /// Looks for parts of the board that are joined as those of a layout are, and opens the popover to choose from them.
    pub(crate) fn offer_layout(
        &mut self,
        title: SharedString,
        block: Arc<Block>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let history = &self.editing.history;
        let (board, version) = (history.board().clone(), history.version());
        // Those that an update has just added, for one.
        let selected = self.selected_on_board();
        let work = move || {
            let twins = block.twins_on(&board).map_err(|part| {
                let name = part.map(|n| block.board().footprints[n as usize].reference());
                name.map_or("No other parts match.".to_owned(), |name| {
                    format!("No match for {name}. It needs the same footprint and connections.")
                })
            })?;
            let offer = |twin: Twin| {
                let has_tracks = block.is_routed(&board, &twin);
                Offer {
                    name: names(&board, &twin.parts).into(),
                    twin,
                    has_tracks,
                    on: !has_tracks,
                }
            };
            let mut offers: Vec<Offer> = twins.into_iter().map(offer).collect();
            offers.sort_by_key(|offer| offer.has_tracks);
            let is_selected = |offer: &Offer| {
                let mut parts = offer.twin.parts.iter();
                parts.any(|&part| selected.contains(&Item::Footprint(part)))
            };
            if offers.iter().any(is_selected) {
                for offer in &mut offers {
                    offer.on &= is_selected(offer);
                }
            }
            Ok::<_, String>(Repeating {
                title,
                block,
                offers,
                version,
            })
        };
        let found = in_background(work, cx);
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            this.update_in(cx, |this, window, cx| match found {
                Some(Ok(mut found)) => {
                    this.name_sheets(&mut found);
                    this.editing.repeating = Some(found);
                    this.open_popover(Popover::Repeat, None, window, cx);
                }
                Some(Err(why)) => this.flash(why, cx),
                None => this.flash("Couldn't look for matching parts.", cx),
            })
        })
        .detach_and_log_err(cx);
    }

    /// Puts the name of the sheet before parts that are on another sheet than the layout.
    fn name_sheets(&self, found: &mut Repeating) {
        let sheet = |part: u32| {
            self.design
                .sheet_of(self.design.board.footprints.get(part as usize)?.reference())
        };
        let is_here = found.block.is_on(&self.design.board);
        let own = is_here.then(|| sheet(found.block.main())).flatten();
        for offer in &mut found.offers {
            let other = sheet(offer.twin.parts[0]).filter(|other| Some(*other) != own);
            if let Some(other) = other {
                offer.name = format!("{}: {}", self.design.sheet_name(other), offer.name).into();
            }
        }
    }

    pub(crate) fn repeat_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let Some(repeating) = &self.editing.repeating else {
            return vec![];
        };
        let small = |text: SharedString| {
            let text = div().text_size(px(12.)).text_color(theme.ink3).child(text);
            text.into_any_element()
        };
        let mut rows = vec![
            heading(repeating.title.clone()).into_any_element(),
            small(repeating.what().into()),
            heading("Lay out the same way").into_any_element(),
        ];
        let mut is_first = true;
        for (n, offer) in repeating.offers.iter().enumerate() {
            if offer.has_tracks && std::mem::take(&mut is_first) {
                rows.push(
                    div()
                        .mt(px(8.))
                        .child(small("Tracks here get replaced:".into()))
                        .into_any_element(),
                );
            }
            let tick = tick(("twin", n), offer.name.clone(), offer.on, &theme)
                .debug_selector(|| format!("twin {n}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let offers = this.editing.repeating.as_mut().map(|r| &mut r.offers);
                    if let Some(offer) = offers.and_then(|offers| offers.get_mut(n)) {
                        offer.on = !offer.on;
                    }
                    cx.notify();
                }));
            rows.push(div().mt(px(4.)).flex().child(tick).into_any_element());
        }
        let has_any = repeating.offers.iter().any(|offer| offer.on);
        // Parts for a block have mostly just come to the board, and lie beside it.
        let mut ways = [
            ("repeathere", "Lay out in place", true),
            ("repeatplace", "Place one by one", false),
        ];
        if !repeating.block.is_on(&self.design.board) {
            ways.reverse();
        }
        rows.extend(ways.into_iter().enumerate().map(|(n, (id, name, in_place))| {
            let way = match n {
                0 => main_button(id, name, &theme).mt(px(12.)),
                _ => button(id, name, &theme).mt(px(6.)),
            };
            let way = way.debug_selector(|| id.into()).w_full();
            let way = way.when(!has_any, |way| way.opacity(0.5)).when(has_any, |way| {
                way.on_click(cx.listener(move |this, _, window, cx| {
                    this.close_overlay(window, cx);
                    this.repeat_layout(in_place, cx);
                }))
            });
            way.into_any_element()
        }));
        rows
    }

    /// Lays the chosen parts out as one step, or hands them to the pointer.
    fn repeat_layout(&mut self, in_place: bool, cx: &mut Context<Self>) {
        let Some(repeating) = self.editing.repeating.take() else {
            return;
        };
        if repeating.version != self.editing.history.version() {
            return self.flash("The board has changed. Start again.", cx);
        }
        let block = repeating.block;
        let chosen = repeating.offers.into_iter().filter(|offer| offer.on);
        let twins = chosen.map(|offer| offer.twin);
        if in_place {
            let twins: Vec<Twin> = twins.collect();
            let parts: Vec<Item> = twins
                .iter()
                .flat_map(|twin| &twin.parts)
                .copied()
                .map(Item::Footprint)
                .collect();
            if self.edit(&Command::RepeatLayout { block, twins }, cx).is_some() {
                self.select_in_view(parts, cx);
            }
        } else {
            let waiting = twins.map(|twin| ToPlace::Layout(block.clone(), twin)).collect();
            self.place_next(waiting, cx);
        }
    }
}

impl Repeating {
    /// What is copied, such as "6 parts, 12 tracks, 2 vias.".
    fn what(&self) -> String {
        let all = in_words(self.block.parts().len(), self.block.others());
        let is_copper = |item: &Item| matches!(item, Item::Track(_) | Item::Via(_));
        if !self.block.others().iter().any(is_copper) {
            return format!("{all}. No tracks in it, so only the placement is repeated.");
        }
        format!("{all}.")
    }
}

/// What a layout is made of, such as "6 parts, 12 tracks, 2 vias".
pub(crate) fn in_words(parts: usize, others: &[Item]) -> String {
    let count = |is_one: fn(&Item) -> bool| others.iter().filter(|item| is_one(item)).count();
    let others = [
        (count(|item| matches!(item, Item::Track(_))), "track"),
        (count(|item| matches!(item, Item::Via(_))), "via"),
        (count(|item| matches!(item, Item::Zone(_))), "area"),
        (count(|item| matches!(item, Item::Shape(_) | Item::Text(_))), "drawing"),
    ];
    let mut all = vec![counted(parts, "part")];
    all.extend(others.iter().filter(|(n, _)| *n > 0).map(|&(n, name)| counted(n, name)));
    all.join(", ")
}

/// The references of a set of parts, the main part first.
fn names(board: &ecad_model::Board, parts: &[u32]) -> String {
    let named = parts
        .iter()
        .take(NAMED)
        .map(|&n| board.footprints[n as usize].reference());
    let named = named.collect::<Vec<_>>().join(", ");
    match parts.len().saturating_sub(NAMED) {
        0 => named,
        more => format!("{named} +{more}"),
    }
}
