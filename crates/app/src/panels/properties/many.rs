//! Several tracks, vias or parts together.

use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::length,
    panels::{
        properties::{
            SOME,
            rows::{pairs_two, row},
        },
        section::list_line,
    },
    widgets::{icon, icons, press, tip, wash},
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn many_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d, u) = (self.theme.clone(), self.design.clone(), self.unit());
        let pick = self.selection.clone();
        let mut on_nets: Vec<(NetId, usize)> = vec![];
        let mut add = |n: NetId| match on_nets.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => on_nets.push((n, 1)),
        };
        let mut sections = vec![];
        let (n, what, buttons) = match &pick {
            Selection::Parts(l) => {
                let arrange = div()
                    .flex()
                    .justify_between()
                    .mx(px(-6.))
                    .children(icons::ALIGN.iter().map(|(id, body)| {
                        let name = crate::commands::index(id).map_or("", |i| crate::commands::COMMANDS[i].title);
                        let ready = self.is_available(id);
                        let id = *id;
                        press(id, name, &t)
                            .when(!ready, |s| s.aria_description("Not available"))
                            .size(px(30.))
                            .justify_center()
                            .rounded(px(9.))
                            .text_color(t.ink2)
                            .hover(|s| s)
                            .when(!ready, |s| s.opacity(0.5))
                            .child(wash(t.raised, 9.))
                            .child(icon(body))
                            .tooltip(tip(&t, format!("{name}, not built yet"), self.keys.text(id)))
                            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
                    }))
                    .into_any_element();
                sections.push(self.section("Arrange", "", vec![arrange], window, cx));
                let groups = d.facts.bom.iter().filter_map(|g| {
                    let parts: Vec<usize> = g.parts.iter().copied().filter(|p| l.contains(p)).collect();
                    (!parts.is_empty()).then_some((g, parts))
                });
                let rows = groups.enumerate().map(|(k, (g, parts))| {
                    let names: Vec<_> = parts.iter().map(|p| d.board.footprints[*p].reference()).collect();
                    list_line(
                        ("group", k),
                        names.join(", "),
                        g.value.clone(),
                        false,
                        self.row_height(),
                        &t,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.select(Selection::Parts(parts.clone()), false, cx)),
                    )
                });
                let rows = vec![Self::wide_rows(rows.collect())];
                sections.push(self.section("Parts", l.len().to_string(), rows, window, cx));
                (
                    l.len(),
                    "parts",
                    vec![
                        self.command_button("rotate", "Rotate", cx),
                        self.command_button("lock", "Lock", cx),
                    ],
                )
            }
            Selection::Tracks(l) => {
                let tracks: Vec<_> = l.iter().filter_map(|i| d.board.tracks.get(*i)).collect();
                let one = |mut v: Vec<i64>| {
                    v.dedup();
                    (v.len() == 1).then(|| v[0])
                };
                let width = one(tracks.iter().map(|t| t.width).collect());
                let layer = one(tracks.iter().map(|t| i64::from(t.layer.0)).collect());
                let layer = layer
                    .and_then(|_| tracks.first())
                    .map(|t| d.layer_name(t.layer).to_owned());
                let rows = vec![
                    row("Width", width.map_or("Mixed".into(), |w| u.show(w as f64, 3))),
                    row("Layer", layer.unwrap_or("Mixed".into())),
                    row("Length", u.show(tracks.iter().map(|t| length(t)).sum(), 2)),
                ];
                tracks.iter().for_each(|t| add(t.net));
                sections.push(self.section("Tracks", u.name(), vec![pairs_two(&t, rows)], window, cx));
                (
                    l.len(),
                    "tracks",
                    vec![self.command_button("delete", "Delete copper", cx)],
                )
            }
            Selection::Vias(l) => {
                l.iter().filter_map(|i| d.board.vias.get(*i)).for_each(|v| add(v.net));
                (
                    l.len(),
                    "vias",
                    vec![self.command_button("delete", "Delete copper", cx)],
                )
            }
            _ => return vec![],
        };
        if !on_nets.is_empty() {
            let rows = on_nets.iter().take(SOME).map(|&(n, count)| {
                list_line(
                    ("net", n.0 as usize),
                    d.net_name(n),
                    count.to_string(),
                    false,
                    self.row_height(),
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Net(n), false, cx)))
            });
            let mut rows = vec![Self::wide_rows(rows.collect())];
            rows.extend(self.cut_short_note(on_nets.len()));
            sections.push(self.section("On nets", on_nets.len().to_string(), rows, window, cx));
        }
        let mut out = vec![self.heading(format!("{n} selected"), format!("{n} {what}"), buttons)];
        out.append(&mut sections);
        out
    }
}
