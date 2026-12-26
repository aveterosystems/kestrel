//! A copper area: its size and layers, and how it is filled.

use ecad_edit::{AreaSetting, Command, Item, Setting};
use ecad_model::{Corners, Hatch, Islands, MM, NetId, PadJoin, Point, PourStyle, Zone};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    editing::boxes::Figure,
    overlays::{FoundKind, MenuLine, OverlayContent},
    settings::Unit,
    widgets::rows::{pairs, row},
    widgets::{boxed_chooser, opens},
    workspace::Workspace,
};

/// What a chooser offers: names, and what each stands for.
type Choices<T> = [(&'static str, T)];

const JOINS: &Choices<PadJoin> = &[
    ("Spokes", PadJoin::Spokes),
    ("Solid", PadJoin::Solid),
    ("Spokes on holes", PadJoin::SpokesOnHoles),
    ("Not joined", PadJoin::None),
];

impl Workspace {
    /// The number of the area, if that is all that is selected and it has copper.
    pub(super) fn only_area(&self, things: &[Item]) -> Option<usize> {
        let [Item::Zone(n)] = things else { return None };
        let zone = self.design.board.zones.get(*n as usize)?;
        zone.keepout.is_none().then_some(*n as usize)
    }

    pub(super) fn area_properties(
        &mut self,
        area: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let zone = self.design.board.zones[area].clone();
        let lock = if self.all_locked() { "Unlock" } else { "Lock" };
        let buttons = vec![
            self.command_button("refillchosen", "Refill", cx),
            self.command_button("lock", lock, cx),
            self.command_button("delete", "Delete", cx),
        ];
        let title = zone.name.as_deref().unwrap_or("Copper area").to_owned();
        let heading = self.heading(title, self.design.net_name(zone.net), buttons);
        let copper = self.area_copper(&zone);
        let net = self.area_net_chooser(&zone, cx).mb(px(8.)).into_any_element();
        let filling = self.area_filling(&zone, window, cx);
        let unit = self.unit().name();
        vec![
            heading,
            self.section("Copper", "", vec![net, copper], window, cx),
            self.section("Filling", unit, filling, window, cx),
        ]
    }

    /// Where its copper is and how much there is of it.
    fn area_copper(&self, zone: &Zone) -> AnyElement {
        let names = zone.layers.iter().map(|layer| self.design.layer_name(layer));
        let size: f64 = zone.fills.iter().map(|fill| size_of(&fill.outline)).sum();
        let state = if self.will_refill() {
            "Being filled"
        } else if self.areas_are_old() {
            "Out of date"
        } else if zone.fills.is_empty() {
            "No copper"
        } else {
            "Up to date"
        };
        let rows = vec![
            row(
                if zone.layers.iter().nth(1).is_some() {
                    "Layers"
                } else {
                    "Layer"
                },
                names.collect::<Vec<_>>().join(", "),
            ),
            row("Size", in_square(size, self.unit())),
            row("Pieces", zone.fills.len().to_string()),
            row("State", state),
        ];
        pairs(&self.theme, rows)
    }

    fn area_filling(&mut self, zone: &Zone, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let clearances = self.figure_boxes(&[Figure::Clearance, Figure::SmallestWidth], window, cx);
        let spokes = self.figure_boxes(&[Figure::SpokeGap, Figure::SpokeWidth], window, cx);
        let priority = self.figure_boxes(&[Figure::Priority], window, cx);
        let pour = &zone.pour;
        let join = self.area_chooser("Pads", JOINS, zone.join, AreaSetting::Join, cx);
        let hatch = match &pour.style {
            PourStyle::Hatched(hatch) => hatch.clone(),
            PourStyle::Solid => Hatch {
                width: MM.max(zone.min_width),
                gap: (MM * 3 / 2).max(zone.min_width),
                ..Hatch::default()
            },
        };
        let styles = [("Solid", PourStyle::Solid), ("Hatched", PourStyle::Hatched(hatch))];
        let style = self.area_chooser("Style", &styles, pour.style.clone(), AreaSetting::Style, cx);
        let size = match pour.corners {
            Corners::Chamfer(size) | Corners::Fillet(size) if size > 0 => size,
            _ => MM,
        };
        let corners = [
            ("Sharp", Corners::Sharp),
            ("Cut", Corners::Chamfer(size)),
            ("Rounded", Corners::Fillet(size)),
        ];
        let corners = self.area_chooser("Corners", &corners, pour.corners, AreaSetting::Corners, cx);
        let least = match pour.islands {
            Islands::RemoveBelow(size) => size,
            _ => 10. * (MM as f64).powi(2),
        };
        let islands = [
            ("Removed", Islands::Remove),
            ("Kept", Islands::Keep),
            ("Large ones kept", Islands::RemoveBelow(least)),
        ];
        let islands = self.area_chooser("Islands", &islands, pour.islands, AreaSetting::Islands, cx);
        let has_spokes = matches!(zone.join, PadJoin::Spokes | PadJoin::SpokesOnHoles);
        let two = |a: Div, b: Div| div().flex().gap(px(6.)).mb(px(6.)).child(a).child(b).into_any_element();
        let mut out = vec![clearances.mb(px(6.)).into_any_element()];
        out.push(two(join, priority.flex_1().min_w_0()));
        if has_spokes {
            out.push(spokes.mb(px(6.)).into_any_element());
        }
        out.push(two(style, corners));
        out.push(two(islands, div().flex_1()));
        out
    }

    /// A named button that shows one property of the area, and lists the others there are.
    pub(super) fn area_chooser<T: Clone + PartialEq + 'static>(
        &self,
        name: &'static str,
        choices: &Choices<T>,
        now: T,
        setting: fn(T) -> AreaSetting,
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = choices.iter().find(|(_, choice)| *choice == now);
        let button = boxed_chooser(name, name, shown.map_or("Other", |(name, _)| *name), &self.theme);
        let choices = choices.to_vec();
        let opened = opens(button, cx, move |this, at, window, cx| {
            let line = |(name, choice): &(&'static str, T)| {
                let to = Setting::Area(setting(choice.clone()));
                let line = MenuLine::new(*name, move |this, _, cx| {
                    let items = this.selection.things();
                    this.edit(&Command::Set { items, to: to.clone() }, cx);
                });
                Some(line.on(*choice == now))
            };
            let list = choices.iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        self.titled(name, opened)
    }

    /// The net of a copper area, which opens the list of nets to choose another from.
    fn area_net_chooser(&self, zone: &Zone, cx: &mut Context<Self>) -> Div {
        let shown = match zone.net {
            NetId::NONE => "No net".to_owned(),
            net => self.design.net_name(net).to_owned(),
        };
        let button = boxed_chooser("areanet", "Net", shown, &self.theme);
        let opened = opens(button, cx, |this, _, window, cx| {
            this.open_palette(Some(FoundKind::AreaNet), window, cx)
        });
        self.titled("Net", opened)
    }

    /// A small name above what it names.
    pub(crate) fn titled(&self, name: &'static str, body: impl IntoElement) -> Div {
        let title = div()
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .mb(px(1.))
            .child(name);
        div().flex_1().min_w_0().child(title).child(body)
    }
}

/// How much a closed line has in it, in square nanometres.
fn size_of(outline: &[Point]) -> f64 {
    let Some(first) = outline.first() else { return 0. };
    // From one of its corners, so that the products stay small enough to be exact.
    let from = |p: &Point| ((p.x - first.x) as f64, (p.y - first.y) as f64);
    let next = outline.iter().cycle().skip(1);
    let twice = outline.iter().zip(next).map(|(a, b)| {
        let ((ax, ay), (bx, by)) = (from(a), from(b));
        ax * by - bx * ay
    });
    twice.sum::<f64>().abs() / 2.
}

fn in_square(size: f64, unit: Unit) -> String {
    match unit {
        Unit::Mm => format!("{:.2} mm²", size / 1e12),
        Unit::Mil => format!("{:.4} in²", size / 25.4e6f64.powi(2)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_with_a_cut_to_its_hole_is_as_large_as_its_copper() {
        let at = |x: i64, y: i64| Point::new(MM * (x + 200), MM * (y + 100));
        let square = [at(0, 0), at(4, 0), at(4, 3), at(0, 3)];
        assert_eq!(in_square(size_of(&square), Unit::Mm), "12.00 mm²");
        let hole = [at(1, 1), at(1, 2), at(2, 2), at(2, 1), at(1, 1)];
        let cut: Vec<Point> = [at(0, 0)]
            .into_iter()
            .chain(hole)
            .chain([at(0, 0), at(4, 0), at(4, 3), at(0, 3)])
            .collect();
        assert_eq!(in_square(size_of(&cut), Unit::Mm), "11.00 mm²");
        assert_eq!(size_of(&[]), 0.);
    }
}
