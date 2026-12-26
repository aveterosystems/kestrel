//! One part: what it is, and its sections in order.

use std::sync::Arc;

use ecad_model::{Footprint, Side, Symbol};
use ecad_nets::{Item, Page, property};
use ecad_parts::what_it_is;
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
            out.push(self.part_naming(part, footprint, window, cx));
        }
        out.extend(self.part_variant(part, window, cx));
        if self.view != View::Board {
            out.extend(self.include_section(window, cx));
        }
        if is_on_board {
            out.push(self.part_position(part, window, cx));
        }
        out.push(self.part_pins(footprint, window, cx));
        out.extend(self.part_fabrication(is_on_board.then_some(part), window, cx));
        if design.has_board {
            out.extend(self.part_model(part, footprint, window, cx));
        }
        out.push(self.part_library(footprint, window, cx));
        out
    }

    fn part_heading(&self, footprint: &Arc<Footprint>, cx: &mut Context<Self>) -> AnyElement {
        if self.view == View::Schematic
            && let Some(heading) = self.symbol_heading(footprint.reference(), cx)
        {
            return heading;
        }
        let (reference, value) = (footprint.reference(), footprint.value());
        let what = what_it_is(
            self.symbol_of(reference).map_or("", |(_, symbol)| &*symbol.id),
            reference,
        );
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

    /// The heading for a part by its symbol. The board may not be updated yet, so the symbol says what it is.
    fn symbol_heading(&self, reference: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (at, symbol) = match &self.selection {
            Selection::Drawn(items) => {
                let &(at, Item::Symbol(n)) = items.first()? else {
                    return None;
                };
                let sheet = self.design.schematic.instances.get(at as usize)?.sheet;
                (
                    at as usize,
                    self.design.schematic.sheets.get(sheet)?.symbols.get(n as usize)?,
                )
            }
            _ => self.symbol_of(reference)?,
        };
        let page = Page::new(&self.design.schematic, at)?;
        let picture = self.symbol_picture(page.sheet(), symbol, page.unit(symbol));
        let value = property(&symbol.properties, "Value").unwrap_or_default();
        let what = what_it_is(&symbol.id, page.reference(symbol)).unwrap_or(value);
        let sheet = self.design.sheet_name(at);
        let about = if what.is_empty() {
            sheet.to_owned()
        } else {
            format!("{what}, {sheet}")
        };
        let commands = [
            Some(("rotate", "Rotate")),
            Some(("mirror", "Mirror")),
            self.other_drawing(),
        ];
        let commands: Vec<_> = commands.into_iter().flatten().collect();
        let buttons = self.head_commands(&commands, cx);
        Some(self.heading_of(picture, page.full_reference(symbol), Some(line(about)), buttons))
    }

    /// The first symbol of a part, and the use of the sheet it is on.
    fn symbol_of(&self, reference: &str) -> Option<(usize, &Symbol)> {
        let &(at, n) = self.design.facts.symbols.get(reference)?.first()?;
        let sheet = self.design.schematic.instances.get(at)?.sheet;
        Some((at, self.design.schematic.sheets.get(sheet)?.symbols.get(n as usize)?))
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
        rows.extend(height.map(|h| pairs(&theme, vec![row("Height", unit.full(h, 2))])));
        self.section("Position", unit.name(), rows, window, cx)
    }

    /// Where it comes from, and ways to change that.
    fn part_library(&mut self, footprint: &Footprint, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let mut about: Rows = vec![];
        if let Some(a) = footprint.description.as_deref().filter(|a| !a.is_empty()) {
            about.push(row("About", a.to_owned()));
        }
        if let Some((_, symbol)) = self.symbol_of(footprint.reference()) {
            about.push(row("Symbol", symbol.id.to_string()));
        }
        if !footprint.library.is_empty() {
            about.push(row("Footprint", footprint.library.to_string()));
        }
        if let Some(sheet) = design.sheet_of(footprint.reference()) {
            about.push(row("Sheet", design.sheet_name(sheet).to_owned()));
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
