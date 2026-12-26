//! Several things together, and one that is neither a part nor on a net of its own.

use std::collections::{HashMap, HashSet};

use ecad_edit::Item;
use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    commands::{COMMANDS, index},
    design::names::length,
    editing::boxes::Figure,
    panels::{properties::SOME, section::list_line},
    widgets::{icon, icons, press, tip, wash},
    workspace::{Selection, Workspace, drawn},
};

/// How many of each kind are selected.
#[derive(Default)]
struct Kinds {
    parts: usize,
    tracks: usize,
    vias: usize,
    areas: usize,
    drawings: usize,
    texts: usize,
}

impl Kinds {
    fn of(things: &[Item]) -> Self {
        let mut kinds = Self::default();
        for thing in things {
            *match thing {
                Item::Footprint(_) => &mut kinds.parts,
                Item::Track(_) => &mut kinds.tracks,
                Item::Via(_) => &mut kinds.vias,
                Item::Zone(_) => &mut kinds.areas,
                Item::Shape(_) => &mut kinds.drawings,
                Item::Text(_) | Item::Property(..) => &mut kinds.texts,
            } += 1;
        }
        kinds
    }

    /// Whether there is nothing but tracks and vias.
    fn all_copper(&self) -> bool {
        self.parts + self.areas + self.drawings + self.texts == 0
    }

    fn in_words(&self) -> String {
        let all = [
            (self.parts, "part"),
            (self.tracks, "track"),
            (self.vias, "via"),
            (self.areas, "copper area"),
            (self.drawings, "drawing"),
            (self.texts, "text"),
        ];
        let some = all.iter().filter(|(n, _)| *n > 0);
        let words = some.map(|(n, what)| {
            if *n == 1 {
                format!("1 {what}")
            } else {
                format!("{n} {what}s")
            }
        });
        words.collect::<Vec<_>>().join(", ")
    }
}

impl Workspace {
    pub(super) fn many_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let design = self.design.clone();
        let things = self.selection.things();
        let kinds = Kinds::of(&things);
        let mut out = vec![self.many_heading(&things, &kinds, cx)];
        if things.len() > 1 {
            out.push(self.arrange_things(window, cx));
        }
        out.extend(self.places_together(&kinds, window, cx));
        let parts: Vec<usize> = things
            .iter()
            .filter_map(|i| {
                if let Item::Footprint(n) = i {
                    Some(*n as usize)
                } else {
                    None
                }
            })
            .collect();
        if !parts.is_empty() {
            out.push(self.selected_part_groups(&parts, window, cx));
        }
        // The texts of a part stay on their layers, so there is nothing to say or change for them alone.
        let has_layers = things.iter().any(|i| !matches!(i, Item::Property(..)));
        if has_layers && kinds.tracks + kinds.drawings + kinds.areas + kinds.texts > 0 {
            out.push(self.lines_together(&things, &kinds, window, cx));
        }
        out.extend(self.lettering_section(window, cx));
        if kinds.vias > 0 {
            let rows = [Figure::ViaSize, Figure::ViaHole].map(|figure| self.figure_row(figure, window, cx));
            out.push(self.section("Vias", kinds.vias.to_string(), rows.into(), window, cx));
            out.extend(self.via_cover(window, cx));
            out.extend(self.via_back_drills(window, cx));
        }
        let nets = things.iter().filter(|i| !matches!(i, Item::Footprint(_)));
        let nets: Vec<NetId> = nets
            .map(|&i| drawn(i).net(&design.board))
            .filter(|n| *n != NetId::NONE)
            .collect();
        if !nets.is_empty() {
            out.push(self.nets_of_selection(&nets, window, cx));
        }
        out
    }

    fn many_heading(&self, things: &[Item], kinds: &Kinds, cx: &mut Context<Self>) -> AnyElement {
        let lock = if self.all_locked() { "Unlock" } else { "Lock" };
        let group = self.group_name();
        let delete = if kinds.all_copper() { "Delete copper" } else { "Delete" };
        let commands = [
            (!kinds.all_copper()).then_some(("rotate", "Rotate")),
            Some(("lock", lock)),
            (kinds.parts > 0).then_some(("side", "Other side")),
            group.is_some().then_some(("ungroup", "Ungroup")),
            (group.is_none() && things.len() > 1).then_some(("group", "Group")),
            Some(("delete", delete)),
        ];
        let commands: Vec<_> = commands.into_iter().flatten().collect();
        let buttons = self.head_commands(&commands, cx);
        if let Some(name) = group {
            return self.heading(name, kinds.in_words(), buttons);
        }
        match things {
            [Item::Text(n)] => {
                let words = self.design.board.texts.get(*n as usize).map_or("", |t| &*t.text);
                self.heading("Text", words.to_owned(), buttons)
            }
            [Item::Property(..)] => self.heading("Text", "It belongs to a part.", buttons),
            [Item::Shape(_)] => self.heading("Drawing", "", buttons),
            [Item::Zone(n)] => {
                let net = self.design.board.zones.get(*n as usize).map_or(NetId::NONE, |z| z.net);
                self.heading("Copper area", self.design.net_name(net), buttons)
            }
            _ => self.heading(format!("{} selected", things.len()), kinds.in_words(), buttons),
        }
    }

    /// Where things are, of those that have a place.
    fn places_together(&mut self, kinds: &Kinds, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let turns = kinds.parts + kinds.texts > 0;
        if !turns && kinds.vias == 0 {
            return None;
        }
        let figures = [Figure::X, Figure::Y, Figure::Angle];
        let boxes = self.figure_boxes(&figures[..2 + usize::from(turns)], window, cx);
        Some(self.section(
            "Position",
            self.unit().name(),
            vec![boxes.into_any_element()],
            window,
            cx,
        ))
    }

    /// The buttons that line things up.
    pub(super) fn arrange_things(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let arrange = div()
            .flex()
            .justify_between()
            .mx(px(-6.))
            .children(icons::ALIGN.iter().map(|(id, body)| {
                let name = index(id).map_or("", |i| COMMANDS[i].title);
                let ready = self.is_available(id);
                let about = self.about_command(id, name);
                let id = *id;
                press(id, name, &theme)
                    .when(!ready, |s| s.aria_description("Not available"))
                    .size(px(30.))
                    // All of them stay in sight in a narrow panel.
                    .flex_shrink(1.)
                    .min_w_0()
                    .justify_center()
                    .rounded(px(9.))
                    .text_color(theme.ink2)
                    .hover(|s| s)
                    .when(!ready, |s| s.opacity(0.5))
                    .child(wash(theme.raised, 9.))
                    .child(icon(body))
                    .tooltip(tip(&theme, about, self.keys.text(id)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
            }))
            .into_any_element();
        self.section("Arrange", "", vec![arrange], window, cx)
    }

    /// The parts that are selected, with those of the same value and footprint together.
    fn selected_part_groups(&mut self, selected: &[usize], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let chosen: HashSet<usize> = selected.iter().copied().collect();
        let mut groups: Vec<(&str, &str, Vec<usize>)> = vec![];
        for part in design.facts.part_list.iter().filter(|part| chosen.contains(part)) {
            let footprint = &design.board.footprints[*part];
            let (value, library) = (footprint.value(), &*footprint.library);
            match groups.iter_mut().find(|g| (g.0, g.1) == (value, library)) {
                Some(group) => group.2.push(*part),
                None => groups.push((value, library, vec![*part])),
            }
        }
        let rows = groups.into_iter().enumerate().map(|(k, (value, _, parts))| {
            let names: Vec<_> = parts.iter().map(|p| design.board.footprints[*p].reference()).collect();
            list_line(
                ("group", k),
                names.join(", "),
                value.to_owned(),
                false,
                self.row_height(),
                &theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Parts(parts.clone()), false, cx)))
        });
        let rows = vec![Self::wide_rows(rows.collect())];
        self.section("Parts", selected.len().to_string(), rows, window, cx)
    }

    /// The width, layer and length of tracks, and of what else is on a layer.
    fn lines_together(
        &mut self,
        things: &[Item],
        kinds: &Kinds,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = self.unit();
        let design = self.design.clone();
        let tracks = things.iter().filter_map(|i| match i {
            Item::Track(n) => design.board.tracks.get(*n as usize),
            _ => None,
        });
        let long: f64 = tracks.map(length).sum();
        let mut body = vec![];
        if kinds.tracks + kinds.drawings > 0 {
            body.push(self.figure_row(Figure::Width, window, cx));
        }
        body.push(self.layer_row(kinds.tracks > 0, cx));
        body.extend(self.fill_tick(cx));
        let title = if kinds.all_copper() { "Tracks" } else { "Drawn as" };
        let note = if kinds.tracks > 0 {
            format!("{} long", unit.full(long, 2))
        } else {
            String::new()
        };
        self.section(title, note, body, window, cx)
    }

    /// The nets of what is selected, with how much is on each.
    fn nets_of_selection(&mut self, nets: &[NetId], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let mut on_nets: Vec<(NetId, usize)> = vec![];
        let mut places = HashMap::new();
        for &net in nets {
            let place = *places.entry(net).or_insert(on_nets.len());
            if place == on_nets.len() {
                on_nets.push((net, 0));
            }
            on_nets[place].1 += 1;
        }
        let rows = on_nets.iter().take(SOME).map(|&(net, count)| {
            list_line(
                ("net", net.0 as usize),
                design.net_marked(net),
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
