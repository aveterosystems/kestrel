//! Putting a part on the board or in the schematic. It follows the pointer until it is placed, which is one step.

use std::{collections::HashSet, sync::Arc};

use ecad_edit::{Command, PartUpdate, Update, schematic::NewSymbol};
use ecad_kicad::load_footprint;
use ecad_model::Point;
use gpui::{Context, Modifiers, Window};

use crate::{
    design::Design,
    drawings::DrawingId,
    parts::{chosen::Part, reading::in_background},
    workspace::{View, Workspace},
};

impl Workspace {
    /// Whether the part goes in the schematic and not on the board. The panel follows the drawing being worked on.
    pub(super) fn places_in_sheet(&self) -> bool {
        if self.parts_docked() {
            self.sheet_active()
        } else {
            self.parts.for_sheet
        }
    }

    /// Why the part on show cannot be placed, in words for the user.
    pub(super) fn why_not_place(&self) -> Option<String> {
        let part = self.parts.part.as_ref()?;
        if self.places_in_sheet() {
            let is_missing = self.design.schematic.instances.is_empty();
            return is_missing.then(|| "There is no schematic to place it on.".into());
        }
        if !self.design.has_board {
            return Some("There is no board to place it on.".into());
        }
        part.body
            .is_none()
            .then(|| "It has no footprint to place on a board.".into())
    }

    /// Takes the part on show in hand.
    pub(super) fn place_part(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_place() {
            return self.flash(why, cx);
        }
        if self.places_in_sheet() {
            return self.place_part_in_sheet(window, cx);
        }
        let Some((part, search)) = self.parts.part.as_ref().zip(self.parts.search.as_ref()) else {
            return;
        };
        let Some(footprint) = part.footprint.clone() else {
            return;
        };
        let file = search.index.find_footprint(&footprint);
        let Some(file) = file.map(|(library, entry)| library.file(entry)) else {
            return;
        };
        let (id, fields) = (part.id.clone(), fields(part, &self.design));
        let layers = self.design.board.layers.clone();
        let read = in_background(cx, move || load_footprint(&file, &layers));
        self.put_back(cx);
        if !self.parts_docked() {
            self.close_overlay(window, cx);
        }
        self.show_flat_board(cx);
        self.panes_focus[1].focus(window, cx);
        let edition = self.edition;
        self.parts.placing = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.edition != edition {
                    return;
                }
                let read = match read {
                    Some(Ok(read)) => read,
                    Some(Err(why)) => return this.flash(format!("{footprint} could not be read: {why}"), cx),
                    None => return this.flash(format!("{footprint} could not be read."), cx),
                };
                let part = PartUpdate {
                    footprint: Some((footprint.as_str().into(), Arc::new(read))),
                    fields,
                    ..PartUpdate::default()
                };
                this.carry_part(part, cx);
                this.part_was_placed(&id, cx);
            });
        }));
    }

    /// Lets the symbol follow the pointer over the schematic, with the footprint that was chosen for it.
    fn place_part_in_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(part) = &self.parts.part else { return };
        let id = part.id.clone();
        let new = NewSymbol {
            footprint: part.footprint.as_deref().map(Into::into),
            ..NewSymbol::new(Arc::new(part.symbol.clone()), Point::ZERO)
        };
        if !self.parts_docked() {
            self.close_overlay(window, cx);
        }
        self.place_new_symbol(new, window, cx);
        self.part_was_placed(&id, cx);
    }

    /// Lets a new part follow the pointer over the board.
    fn carry_part(&mut self, part: PartUpdate, cx: &mut Context<Self>) {
        let add = Command::Update(Arc::new(Update {
            add: vec![(Point::ZERO, part)],
            ..Update::default()
        }));
        self.carry_new(&add, "Place a part", Some(Point::ZERO), cx);
        let at = self
            .pointer_on_board()
            .unwrap_or_else(|| self.board_canvas.read(cx).drawer().eye.middle());
        self.carry_to(at, Modifiers::default(), cx);
    }

    /// Makes sure that the board can be seen in 2D, where things are placed.
    fn show_flat_board(&mut self, cx: &mut Context<Self>) {
        self.split_in_3d = false;
        if !matches!(self.view, View::Split | View::Board) || self.drawing_in_pane(1) != DrawingId::Board {
            self.set_view(View::Board, cx);
        }
    }
}

/// What the new part says of itself: the next free reference, and what its symbol says.
fn fields(part: &Part, design: &Design) -> Vec<(Arc<str>, Arc<str>)> {
    let own = |name: &str| {
        let property = part.symbol.properties.iter().find(|property| &*property.name == name);
        property.map_or("", |property| &*property.text.text)
    };
    let prefix = own("Reference").trim_end_matches(|c: char| c.is_ascii_digit() || c == '?');
    let on_board = design.board.footprints.iter().map(|footprint| footprint.reference());
    let in_schematic = design.facts.symbols.keys().map(|reference| &**reference);
    let taken: HashSet<&str> = on_board.chain(in_schematic).collect();
    let mut numbers = (1..).map(|n| format!("{prefix}{n}"));
    let reference = numbers.find(|name| !taken.contains(&**name)).unwrap_or_default();
    let fields = [
        ("Reference", reference.as_str()),
        ("Value", own("Value")),
        ("Datasheet", &part.datasheet),
        ("Description", &part.description),
    ];
    let fields = fields.into_iter().filter(|(_, text)| !text.is_empty());
    fields.map(|(name, text)| (name.into(), text.into())).collect()
}
