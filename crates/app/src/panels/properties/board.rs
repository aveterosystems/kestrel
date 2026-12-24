//! The board itself: its size, copper, stack and rules.

use ecad_model::{Nm, StackKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    layout::Panel,
    panels::{
        properties::rows::{cells, grey, pairs_two, row, text},
        tables::cells::stack_name,
    },
    widgets::swatch,
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn board_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let unit = self.unit();
        let facts = &design.facts;
        let layers = format!("{} layers", facts.copper.len());
        let about = facts.size.map_or(layers.clone(), |(w, h)| {
            format!("{} × {}, {layers}", unit.show(w as f64, 1), unit.full(h as f64, 1))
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
        out.push(self.net_classes(window, cx));
        let bars = self.layer_bars(&by);
        out.push(self.section("Copper by layer", unit.name(), vec![bars], window, cx));

        out.push(self.stackup(window, cx));
        out
    }

    fn net_classes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let unit = self.unit();
        let show = |v: Option<Nm>| text(v.map_or("–".to_owned(), |v| unit.show(v as f64, 3)));
        let mut classes = vec![
            self.rules_link("All rules", cx),
            cells(vec![
                (0., grey("Class", &theme)),
                (-74., grey("Width", &theme)),
                (-74., grey("Clearance", &theme)),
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
        self.section("Net classes", unit.name(), classes, window, cx)
    }

    fn stackup(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let unit = self.unit();
        let mut stack = vec![
            cells(vec![
                (84., grey("Layer", &theme)),
                (0., grey("Material", &theme)),
                (-40., grey("µm", &theme)),
                (-36., grey("εr", &theme)),
            ])
            .into_any_element(),
        ];
        let mut sum = 0;
        for ply in design.board.stackup.iter().filter(|p| p.thickness > 0) {
            sum += ply.thickness;
            let colour = if let StackKind::Copper(l) = ply.kind {
                Some(self.colour_of(l))
            } else {
                None
            };
            let name = div()
                .flex()
                .items_center()
                .gap(px(6.))
                .children(colour.map(swatch))
                .child(stack_name(ply).to_owned());
            let plain = if colour.is_some() { "Copper" } else { "Mask" };
            stack.push(
                cells(vec![
                    (84., name.into_any_element()),
                    (0., text(ply.material.as_deref().unwrap_or(plain).to_owned())),
                    (-40., text(format!("{:.0}", ply.thickness as f64 / 1e3))),
                    (-36., text(ply.permittivity.map_or(String::new(), |e| e.to_string()))),
                ])
                .into_any_element(),
            );
        }
        self.section("Stackup", unit.full(sum as f64, 2), stack, window, cx)
    }
}
