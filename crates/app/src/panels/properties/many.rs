//! Several tracks, vias or parts together.

use ecad_model::{NetId, Track};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    commands::{COMMANDS, index},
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
        let design = self.design.clone();
        let selection = self.selection.clone();
        let mut sections = vec![];
        let (count, what, buttons, nets) = match &selection {
            Selection::Parts(parts) => {
                sections.push(self.arrange_parts(window, cx));
                sections.push(self.selected_part_groups(parts, window, cx));
                let buttons = vec![
                    self.command_button("rotate", "Rotate", cx),
                    self.command_button("lock", "Lock", cx),
                ];
                (parts.len(), "parts", buttons, vec![])
            }
            Selection::Tracks(list) => {
                let tracks: Vec<_> = list.iter().filter_map(|i| design.board.tracks.get(*i)).collect();
                sections.push(self.tracks_together(&tracks, window, cx));
                let buttons = vec![self.command_button("delete", "Delete copper", cx)];
                (list.len(), "tracks", buttons, tracks.iter().map(|t| t.net).collect())
            }
            Selection::Vias(list) => {
                let vias = list.iter().filter_map(|i| design.board.vias.get(*i));
                let buttons = vec![self.command_button("delete", "Delete copper", cx)];
                (list.len(), "vias", buttons, vias.map(|v| v.net).collect())
            }
            _ => return vec![],
        };
        if !nets.is_empty() {
            sections.push(self.nets_of_selection(&nets, window, cx));
        }
        let mut out = vec![self.heading(format!("{count} selected"), format!("{count} {what}"), buttons)];
        out.append(&mut sections);
        out
    }

    /// The buttons that line parts up.
    fn arrange_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let arrange = div()
            .flex()
            .justify_between()
            .mx(px(-6.))
            .children(icons::ALIGN.iter().map(|(id, body)| {
                let name = index(id).map_or("", |i| COMMANDS[i].title);
                let ready = self.is_available(id);
                let id = *id;
                press(id, name, &theme)
                    .when(!ready, |s| s.aria_description("Not available"))
                    .size(px(30.))
                    .justify_center()
                    .rounded(px(9.))
                    .text_color(theme.ink2)
                    .hover(|s| s)
                    .when(!ready, |s| s.opacity(0.5))
                    .child(wash(theme.raised, 9.))
                    .child(icon(body))
                    .tooltip(tip(&theme, format!("{name}, not built yet"), self.keys.text(id)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
            }))
            .into_any_element();
        self.section("Arrange", "", vec![arrange], window, cx)
    }

    /// The parts that are selected, with those of the same value and footprint together.
    fn selected_part_groups(&mut self, selected: &[usize], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let groups = design.facts.bom.iter().filter_map(|line| {
            let parts: Vec<usize> = line.parts.iter().copied().filter(|p| selected.contains(p)).collect();
            (!parts.is_empty()).then_some((line, parts))
        });
        let rows = groups.enumerate().map(|(k, (line, parts))| {
            let names: Vec<_> = parts.iter().map(|p| design.board.footprints[*p].reference()).collect();
            list_line(
                ("group", k),
                names.join(", "),
                line.value.clone(),
                false,
                self.row_height(),
                &theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Parts(parts.clone()), false, cx)))
        });
        let rows = vec![Self::wide_rows(rows.collect())];
        self.section("Parts", selected.len().to_string(), rows, window, cx)
    }

    /// What the tracks have in common.
    fn tracks_together(&mut self, tracks: &[&Track], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let unit = self.unit();
        let one = |mut v: Vec<i64>| {
            v.dedup();
            (v.len() == 1).then(|| v[0])
        };
        let width = one(tracks.iter().map(|t| t.width).collect());
        let layer = one(tracks.iter().map(|t| i64::from(t.layer.0)).collect());
        let layer = layer
            .and_then(|_| tracks.first())
            .map(|t| design.layer_name(t.layer).to_owned());
        let rows = vec![
            row("Width", width.map_or("Mixed".into(), |w| unit.show(w as f64, 3))),
            row("Layer", layer.unwrap_or("Mixed".into())),
            row("Length", unit.show(tracks.iter().map(|t| length(t)).sum(), 2)),
        ];
        self.section("Tracks", unit.name(), vec![pairs_two(&theme, rows)], window, cx)
    }

    /// The nets of what is selected, with how much is on each.
    fn nets_of_selection(&mut self, nets: &[NetId], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let mut on_nets: Vec<(NetId, usize)> = vec![];
        for &net in nets {
            match on_nets.iter_mut().find(|x| x.0 == net) {
                Some(x) => x.1 += 1,
                None => on_nets.push((net, 1)),
            }
        }
        let rows = on_nets.iter().take(SOME).map(|&(net, count)| {
            list_line(
                ("net", net.0 as usize),
                design.net_name(net),
                count.to_string(),
                false,
                self.row_height(),
                &theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Net(net), false, cx)))
        });
        let mut rows = vec![Self::wide_rows(rows.collect())];
        rows.extend(self.cut_short_note(on_nets.len()));
        self.section("On nets", on_nets.len().to_string(), rows, window, cx)
    }
}
