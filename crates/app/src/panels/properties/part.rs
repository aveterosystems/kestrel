//! One part: what it is, and its sections in order.

use std::sync::Arc;

use ecad_actions::standing::Standing;
use ecad_model::{Footprint, Side};
use ecad_nets::Item;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    editing::boxes::Figure,
    widgets::{
        Seg, choice, marked,
        rows::{Rows, named, pairs, row},
        seg,
    },
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(super) fn part_properties(
        &mut self,
        part: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let design = self.design.clone();
        let Some(footprint) = design.board.footprints.get(part) else {
            return vec![];
        };
        // A symbol that is selected on a sheet is not moved on the board from there, and without a board a part has no
        // place.
        let on_board = design.has_board && self.view != View::Schematic;
        let is_on_board = on_board && matches!(self.selection, Selection::Parts(_));
        let mut out = vec![self.part_heading(footprint, cx)];
        if self.view != View::Board {
            out.extend(self.fields_section(window, cx));
        } else if is_on_board {
            out.push(self.part_naming(footprint, window, cx));
        }
        out.extend(self.datasheet_section(footprint.reference(), window, cx));
        out.extend(self.part_variant(part, window, cx));
        if self.view != View::Board {
            out.extend(self.include_section(window, cx));
        }
        if is_on_board {
            out.push(self.part_position(part, window, cx));
            out.extend(self.heat_section(footprint.reference(), window, cx));
            out.extend(self.layout_needs_section(&[part], window, cx));
            out.extend(self.part_keeps_clear(part, window, cx));
        }
        out.extend(self.part_pins(footprint.reference(), &footprint.pads, window, cx));
        out.extend(self.part_fabrication(is_on_board.then_some(part), window, cx));
        if design.has_board {
            out.extend(self.part_model(part, footprint, window, cx));
        }
        out.push(self.part_library(footprint, window, cx));
        out
    }

    fn part_heading(&self, footprint: &Arc<Footprint>, cx: &mut Context<Self>) -> AnyElement {
        // The board may not be updated yet, so on a sheet the symbol says what it is.
        if self.sheet_active() {
            let place = match &self.selection {
                Selection::Drawn(items) => items.first().and_then(|&(at, item)| match item {
                    Item::Symbol(n) => Some((at as usize, n)),
                    _ => None,
                }),
                _ => self.symbol_of(footprint.reference()),
            };
            let commands = [
                Some(("rotate", "Rotate")),
                Some(("mirror", "Mirror")),
                self.other_drawing(),
            ];
            let commands: Vec<_> = commands.into_iter().flatten().collect();
            if let Some(heading) = place.and_then(|place| self.symbol_heading(place, &commands, cx)) {
                return heading;
            }
        }
        let (reference, value) = (footprint.reference(), footprint.value());
        let what = self.design.what_part_is(footprint);
        let about = match what {
            Some(what) if !value.is_empty() => format!("{what}, {value}"),
            what => what.unwrap_or(value).to_owned(),
        };
        let commands = [Some(("rotate", "Rotate")), Some(("lock", "Lock")), self.other_drawing()];
        let commands: Vec<_> = commands.into_iter().flatten().collect();
        let picture = self
            .design
            .has_board
            .then(|| self.part_picture(footprint.clone()).into_any_element());
        self.heading_of(
            picture,
            reference.to_owned(),
            Some(line(about)),
            self.head_commands(&commands, cx),
        )
    }

    /// The library and name of a part's symbol. Empty when the schematic does not have the part.
    pub(super) fn symbol_id(&self, reference: &str) -> &str {
        let symbol = self.symbol_of(reference).and_then(|(at, n)| self.symbol_at(at, n));
        symbol.map_or("", |symbol| &symbol.id)
    }

    fn part_position(&mut self, part: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let unit = self.unit();
        let boxes = self
            .figure_boxes(&[Figure::X, Figure::Y, Figure::Angle], window, cx)
            .mb(px(6.));
        let is_below = self.design.board.footprints[part].side == Side::Bottom;
        let sides = vec![choice("Top"), choice("Bottom")];
        let on = Some(usize::from(is_below));
        let side = seg(
            "part side",
            Seg::Wide,
            sides,
            on,
            &theme,
            cx,
            move |this, n, window, cx| {
                if n != usize::from(is_below) {
                    this.run("side", window, cx);
                }
            },
        );
        let mut rows = vec![
            boxes.into_any_element(),
            // Its frame is always seen, so it ends where the boxes above it do.
            named(&theme, "Side", div().pr(px(6.)).child(side.w_full())).into_any_element(),
        ];
        let height = self.board_3d.canvas.read(cx).drawer().height(part);
        let mut facts = Vec::from_iter(height.map(|h| row("Height", unit.full(h, 2))));
        let opening = Standing::of(&self.design.board, part as u32).and_then(|standing| standing.opening);
        if let Some(opening) = opening {
            facts.push(row("Opens to", opening.to()));
            facts.extend(opening.edge_line().map(|(axis, at, over)| {
                let (at, over) = (unit.full(at as f64, 2), unit.full(over as f64, 2));
                row("Edge line", format!("{axis} {at}, {over} over it"))
            }));
        }
        if !facts.is_empty() {
            rows.push(pairs(&theme, facts));
        }
        self.section("Position", unit.name(), rows, window, cx)
    }

    /// Where it comes from, and ways to change that.
    fn part_library(&mut self, footprint: &Footprint, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let mut about: Rows = vec![];
        let symbol = self.symbol_id(footprint.reference());
        if !symbol.is_empty() {
            about.push(row("Symbol", symbol.to_owned()));
        }
        if !footprint.library.is_empty() {
            about.push(row("Footprint", footprint.library.to_string()));
        }
        if let Some(sheet) = design.sheet_of(footprint.reference()) {
            about.push(row("Sheet", design.sheet_name(sheet).to_owned()));
        }
        if let Some(a) = footprint.description.as_deref().filter(|a| !a.is_empty()) {
            about.push(row("About", a.to_owned()));
        }
        let mut rows = vec![pairs(&theme, about)];
        rows.push(match self.view {
            View::Schematic => self.command_link("editsym", "Edit symbol", cx),
            _ => self.command_link("editfp", "Edit footprint", cx),
        });
        self.section("Library", "", rows, window, cx)
    }
}

fn line(text: String) -> AnyElement {
    div().truncate().child(marked(text)).into_any_element()
}
