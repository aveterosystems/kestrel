//! Choosing a finding: it shows in the properties, and the drawings go to its place and light up what it is about.

use std::{sync::Arc, time::Instant};

use ecad_model::{LayerId, LayerKind, Nm, Point, Rect, Side, mm};
use ecad_nets::Item as Drawn;
use ecad_render::Item;
use ecad_rules::ItemId;
use gpui::{AppContext, Context, Task};

use super::{
    Set,
    finding::{Amount, Finding, Findings, Place},
    gap::{self, Gap},
};
use crate::{
    drawings::{board::CLOSE, schematic},
    layout::Panel,
    workspace::{Selection, View, Workspace},
};

/// The finding that is looked at.
pub(crate) struct Chosen {
    pub set: Set,
    /// Its place among the findings.
    pub at: usize,
    /// Its place in the list when it was chosen, from where to go on once it is accepted and leaves that.
    listed: usize,
    /// The distance that is wrong, once it is known where it is.
    pub gap: Option<Gap>,
    _measuring: Option<Task<()>>,
}

/// The most interface pixels a millimetre takes when the view goes to a finding.
const CLOSEST: f64 = 400.;

impl Workspace {
    pub(crate) fn chosen_finding(&self) -> Option<(&Chosen, &Finding)> {
        let chosen = self.checks.chosen.as_ref()?;
        let findings = self.checks.of(chosen.set).findings.as_ref()?;
        Some((chosen, findings.all.get(chosen.at)?))
    }

    /// Looks at one finding, in place of whatever was selected.
    pub(crate) fn choose_finding(&mut self, set: Set, at: usize, cx: &mut Context<Self>) {
        let findings = self.checks.of(set).findings.clone();
        let Some(finding) = findings.as_ref().and_then(|findings| findings.all.get(at)) else {
            return;
        };
        self.select(Selection::Nothing, true, cx);
        self.checks.wants_reason = false;
        self.checks.chosen = Some(Chosen {
            set,
            at,
            listed: self
                .findings_in_order(set)
                .iter()
                .position(|other| *other == at)
                .unwrap_or(0),
            gap: None,
            _measuring: self.measure_gap(finding, cx),
        });
        self.selected_at = Instant::now();
        self.scroll("props").set_offset(gpui::Point::default());
        self.show_in_table(set, at);
        let table = self.settings.layout.dock;
        match finding.place {
            Place::Board { at, .. } => self.go_on_board(finding, at, cx),
            Place::Sheet { sheet, at } => {
                self.show_sheet(sheet, cx);
                self.go_on_sheet(finding, Some(at), cx);
            }
        }
        // The list it was chosen from stays open, also if the other view has a layout of its own.
        if table.is_some() && self.settings.layout.dock != table {
            self.change_layout(cx, |l| {
                l.dock = table;
                l.show(Panel::Tables, true);
            });
        }
        cx.notify();
    }

    /// Leaves the finding that is looked at.
    pub(crate) fn leave_finding(&mut self, cx: &mut Context<Self>) {
        if self.checks.chosen.take().is_some() {
            self.selected_at = Instant::now();
            cx.notify();
        }
    }

    /// Goes to the next finding in the order of its table, or to the one before, and round at the end.
    pub(crate) fn step_finding(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(set) = self.set_to_step() else {
            self.flash("No findings.", cx);
            return;
        };
        let list = self.findings_in_order(set);
        let last = list.len() - 1;
        let next = match self.checks.chosen.as_ref().filter(|c| c.set == set) {
            None if forward => 0,
            None => last,
            Some(chosen) => {
                let place = list.iter().position(|at| *at == chosen.at);
                // What followed one that has left the list is now in its place.
                let (before, after) = place.map_or((chosen.listed, chosen.listed), |place| (place, place + 1));
                match forward {
                    true if after > last => 0,
                    true => after,
                    false => before.checked_sub(1).unwrap_or(last).min(last),
                }
            }
        };
        self.choose_finding(set, list[next], cx);
    }

    /// The set the next finding comes from: that of the one looked at, of the table on show, or of the drawing.
    fn set_to_step(&self) -> Option<Set> {
        let of_table = self.settings.layout.dock.and_then(Set::of);
        let of_drawing = if self.sheet_active() {
            Set::Schematic
        } else {
            Set::Board
        };
        let wanted = [self.checks.chosen.as_ref().map(|c| c.set), of_table, Some(of_drawing)];
        let mut sets = wanted.into_iter().flatten().chain(Set::ALL);
        sets.find(|set| !self.findings_in_order(*set).is_empty())
    }

    /// Finds the one that is looked at among those of a new run.
    pub(super) fn follow_chosen(&mut self, set: Set, old: Option<Arc<Findings>>, cx: &mut Context<Self>) {
        let Some(chosen) = self.checks.chosen.as_ref().filter(|chosen| chosen.set == set) else {
            return;
        };
        let new = self.checks.of(set).findings.clone();
        let was = old.as_ref().and_then(|old| old.all.get(chosen.at));
        let same =
            |f: &Finding| was.is_some_and(|was| (f.kind, &f.between, f.place) == (was.kind, &was.between, was.place));
        let alike = new
            .iter()
            .flat_map(|new| new.all.iter().enumerate())
            .filter(|(_, f)| same(f));
        // Two pads at one place can both be wrong. Their numbers tell them apart, unless something has come or gone.
        let now = alike.min_by_key(|(_, f)| was.is_some_and(|was| f.items != was.items));
        let Some((at, finding)) = now else {
            return self.leave_finding(cx);
        };
        let measuring = self.measure_gap(finding, cx);
        if let Some(chosen) = &mut self.checks.chosen {
            (chosen.at, chosen._measuring) = (at, measuring);
        }
    }

    /// Finds the two spots a distance is between, which takes a while beside a large copper area.
    fn measure_gap(&self, finding: &Finding, cx: &mut Context<Self>) -> Option<Task<()>> {
        let Place::Board { layer, .. } = finding.place else {
            return None;
        };
        let checked = self
            .checks
            .checked
            .clone()
            .filter(|_| !self.is_out_of_date(Set::Board))?;
        let finding = finding.clone();
        let work = cx.background_spawn(async move { gap::between(&finding, layer, checked.rules()) });
        Some(cx.spawn(async move |this, cx| {
            let gap = work.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                if let Some(chosen) = &mut this.checks.chosen {
                    chosen.gap = gap;
                    cx.notify();
                }
            });
        }))
    }

    /// Brings a finding into view on the board, from the side it is on.
    fn go_on_board(&mut self, finding: &Finding, at: Point, cx: &mut Context<Self>) {
        if matches!(self.view, View::Schematic | View::Simulate) {
            self.set_view(View::Board, cx);
        }
        self.split_in_3d = false;
        self.see_layer_of(finding, cx);
        let design = self.design.clone();
        // After an edit the numbers may stand for other parts.
        let known = !self.is_out_of_date(Set::Board);
        let parts = finding
            .items
            .iter()
            .filter(|id| known && matches!(id, ItemId::Footprint(_)));
        let parts = parts.fold(Rect::EMPTY, |area, id| area.union(drawn_as(*id).bounds(&design.board)));
        let (area, most) = match finding.found {
            Some(Amount::Length(gap)) if gap > 0 => (around(at, (gap * 6).clamp(mm(0.4), mm(2.))), CLOSEST),
            _ if !parts.is_empty() => (parts, CLOSE),
            // Whole tracks and areas reach far beyond the place.
            _ => (around(at, mm(1.5)), CLOSEST),
        };
        self.update_board(cx, |board| board.eye.look_into(area, most));
        self.update_board_3d(cx, |solid| solid.eye.reveal(area));
        // The part on the schematic comes up beside it.
        let beside = self.view == View::Split && !self.settings.layout.twin;
        if let Some(&(sheet, _)) = finding.symbols.first().filter(|_| beside) {
            self.set_sheet(sheet as usize, cx);
            self.go_on_sheet(finding, None, cx);
        }
    }

    /// Turns the board and changes the layer so that the finding can be seen.
    fn see_layer_of(&mut self, finding: &Finding, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let Place::Board { layer, .. } = finding.place else {
            return;
        };
        if let Some(copper) = layer.and_then(|layer| design.copper_at(layer)) {
            self.set_layer(copper, cx);
            return;
        }
        let kind = layer.and_then(|layer| design.board.layers.get(layer.0 as usize));
        let part = match finding.items[..] {
            [ItemId::Footprint(part), ..] => design.board.footprints.get(part as usize),
            _ => None,
        };
        match kind
            .filter(|l| l.kind != LayerKind::Edge)
            .map(|l| l.side)
            .or(part.map(|p| p.side))
        {
            Some(Side::Top) => self.see_board_side(false, cx),
            Some(Side::Bottom) => self.see_board_side(true, cx),
            _ => {}
        }
    }

    /// Brings what a finding is about into view on the sheet that is on show.
    fn go_on_sheet(&self, finding: &Finding, at: Option<Point>, cx: &mut Context<Self>) {
        let Some(scene) = self.design.sheets.get(self.sheet).and_then(Option::as_ref) else {
            return;
        };
        let place = at.map_or(Rect::EMPTY, |at| around(at, mm(6.)));
        let here = finding.symbols.iter().filter(|spot| spot.0 as usize == self.sheet);
        let whole = here.fold(place, |area, spot| area.union(scene.item_bounds(spot.1)));
        // Things far apart are not shown at once, as nothing could be read then.
        let is_near =
            |area: &Rect| area.is_empty() || (area.max.x - area.min.x).max(area.max.y - area.min.y) < mm(120.);
        let area = if is_near(&whole) || place.is_empty() {
            whole
        } else {
            place
        };
        self.update_sheet(cx, |sheet| sheet.eye.look_into(area, schematic::CLOSE));
    }

    /// The layer of the finding, which is drawn even if it is hidden.
    pub(crate) fn chosen_layer(&self) -> Option<LayerId> {
        match self.chosen_finding()?.1.place {
            Place::Board { layer, .. } => layer,
            Place::Sheet { .. } => None,
        }
    }

    /// What the finding is about on the board, to light up. After an edit these may be other things.
    pub(crate) fn chosen_items(&self) -> Vec<Item> {
        if let Some(items) = self.changing_items() {
            return items;
        }
        let chosen = self
            .chosen_finding()
            .filter(|(chosen, _)| !self.is_out_of_date(chosen.set));
        chosen.map_or(vec![], |(_, f)| f.items.iter().map(|id| drawn_as(*id)).collect())
    }

    /// The same on the sheet that is on show.
    pub(crate) fn chosen_symbols(&self) -> Vec<Drawn> {
        if let Some(symbols) = self.changing_symbols() {
            return symbols;
        }
        let spots = self.chosen_finding().map_or(&[][..], |(_, finding)| &finding.symbols);
        spots
            .iter()
            .filter(|spot| spot.0 as usize == self.sheet)
            .map(|spot| spot.1)
            .collect()
    }

    /// The place of the one that is looked at among those of its kind, and how many of those there are.
    pub(crate) fn place_in_kind(&self) -> Option<(usize, usize)> {
        let (chosen, finding) = self.chosen_finding()?;
        let all = &self.checks.of(chosen.set).findings.as_ref()?.all;
        let alike = |other: &Finding| other.kind == finding.kind && other.is_accepted() == finding.is_accepted();
        let before = all[..chosen.at].iter().filter(|f| alike(f)).count();
        Some((
            before + 1,
            before + all[chosen.at..].iter().filter(|f| alike(f)).count(),
        ))
    }
}

fn around(at: Point, by: Nm) -> Rect {
    Rect::around([at - Point::new(by, by), at + Point::new(by, by)])
}

/// The same thing in the drawing of the board.
fn drawn_as(id: ItemId) -> Item {
    match id {
        ItemId::Track(i) => Item::Track(i),
        ItemId::Via(i) => Item::Via(i),
        ItemId::Zone(i) => Item::Zone(i),
        ItemId::Shape(i) => Item::Shape(i),
        ItemId::Text(i) => Item::Text(i),
        // A drawing in a part cannot be lit on its own.
        ItemId::Footprint(i) | ItemId::FootprintShape(i, _) => Item::Footprint(i),
        ItemId::Pad(part, i) => Item::Pad(part, i),
        ItemId::FootprintZone(part, i) => Item::PartZone(part, i),
        ItemId::FootprintText(part, i) => Item::PartText(part, i),
        ItemId::PropertyText(part, i) => Item::Property(part, i),
    }
}
