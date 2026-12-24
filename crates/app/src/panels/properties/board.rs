//! The board itself: its size, copper, stack and rules.

use ecad_model::{Nm, StackKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    layout::Panel,
    panels::{
        properties::rows::{cells, pairs_two, row, text},
        tables::cells::stack_name,
    },
    widgets::swatch,
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn board_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let u = self.unit();
        let facts = &design.facts;
        let layers = format!("{} layers", facts.copper.len());
        let about = facts.size.map_or(layers.clone(), |(w, h)| {
            format!("{} × {}, {layers}", u.show(w as f64, 1), u.full(h as f64, 1))
        });
        let mut by = vec![(0., 0); facts.copper.len()];
        for n in &facts.nets {
            for (sum, b) in by.iter_mut().zip(&n.by_layer) {
                sum.0 += b.0;
                sum.1 += b.1;
            }
        }
        let mut out = vec![self.heading("Board", about, vec![])];
        let unknown = div().text_color(theme.ink3).child("–").into_any_element();
        let routing = pairs_two(
            &theme,
            vec![
                row("Nets", facts.net_list.len().to_string()),
                ("To route".into(), unknown),
                row("Parts", facts.part_list.len().to_string()),
                row("Vias", design.board.vias.len().to_string()),
            ],
        );
        out.push(self.section("Routing", "", vec![routing], window, cx));
        if !self.settings.layout.is_seen(Panel::Health) {
            out.extend(self.health_sections(window, cx));
        }
        let grey = |s: &'static str| div().text_color(theme.ink3).child(s).into_any_element();
        let show = |v: Option<Nm>| text(v.map_or("–".to_owned(), |v| u.show(v as f64, 3)));
        let mut classes = vec![
            self.rules_link("All rules", cx),
            cells(vec![
                (0., grey("Class")),
                (-74., grey("Width")),
                (-74., grey("Clearance")),
            ])
            .into_any_element(),
        ];
        classes.extend(design.board.classes.iter().map(|c| {
            cells(vec![
                (0., text(c.name.to_string())),
                (-74., show(c.track_width)),
                (-74., show(c.clearance)),
            ])
            .into_any_element()
        }));
        let unit = u.name();
        out.push(self.section("Net classes", unit, classes, window, cx));
        let bars = self.layer_bars(&by);
        out.push(self.section("Copper by layer", unit, vec![bars], window, cx));

        let mut stack = vec![
            cells(vec![
                (84., grey("Layer")),
                (0., grey("Material")),
                (-40., grey("µm")),
                (-36., grey("εr")),
            ])
            .into_any_element(),
        ];
        let mut sum = 0;
        for s in design.board.stackup.iter().filter(|s| s.thickness > 0) {
            sum += s.thickness;
            let colour = if let StackKind::Copper(l) = s.kind {
                Some(self.colour_of(l))
            } else {
                None
            };
            let name = div()
                .flex()
                .items_center()
                .gap(px(6.))
                .children(colour.map(swatch))
                .child(stack_name(s).to_owned());
            let plain = if colour.is_some() { "Copper" } else { "Mask" };
            stack.push(
                cells(vec![
                    (84., name.into_any_element()),
                    (0., text(s.material.as_deref().unwrap_or(plain).to_owned())),
                    (-40., text(format!("{:.0}", s.thickness as f64 / 1e3))),
                    (-36., text(s.permittivity.map_or(String::new(), |e| e.to_string()))),
                ])
                .into_any_element(),
            );
        }
        out.push(self.section("Stackup", u.full(sum as f64, 2), stack, window, cx));
        out
    }
}
