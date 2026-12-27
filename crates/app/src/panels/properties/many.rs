//! Several things together, and one that is neither a part nor on a net of its own.

use std::collections::{BTreeSet, HashMap};

use ecad_edit::{Item, dimension_number};
use ecad_model::{Board, NetId};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    commands::{COMMANDS, index},
    design::names::length,
    editing::boxes::Figure,
    layout::Part,
    panels::{properties::SOME, section::list_line},
    widgets::{icon, icons, press, tip, wash},
    workspace::{Selection, View, Workspace, drawn},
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
    dimensions: usize,
}

impl Kinds {
    /// The lines and the text of a dimension count as one thing.
    fn of(things: &[Item], board: &Board) -> Self {
        let mut kinds = Self::default();
        let mut dimensions = BTreeSet::new();
        for thing in things {
            if let Some(number) = dimension_number(board, *thing) {
                dimensions.insert(number);
                continue;
            }
            *match thing {
                Item::Footprint(_) => &mut kinds.parts,
                Item::Track(_) => &mut kinds.tracks,
                Item::Via(_) => &mut kinds.vias,
                Item::Zone(_) => &mut kinds.areas,
                Item::Shape(_) => &mut kinds.drawings,
                Item::Text(_) | Item::Property(..) => &mut kinds.texts,
            } += 1;
        }
        kinds.dimensions = dimensions.len();
        kinds
    }

    fn count(&self) -> usize {
        let copper = self.tracks + self.vias + self.areas;
        self.parts + copper + self.drawings + self.texts + self.dimensions
    }

    /// Whether there is nothing but tracks and vias.
    fn all_copper(&self) -> bool {
        self.count() == self.tracks + self.vias
    }

    fn only_parts(&self) -> bool {
        self.parts > 0 && self.count() == self.parts
    }

    fn in_words(&self) -> String {
        let all = [
            (self.parts, "part"),
            (self.tracks, "track"),
            (self.vias, "via"),
            (self.areas, "copper area"),
            (self.drawings, "drawing"),
            (self.texts, "text"),
            (self.dimensions, "dimension"),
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
        let kinds = Kinds::of(&things, &design.board);
        let mut out = vec![self.many_heading(&things, &kinds, cx)];
        if things.len() > 1 {
            out.extend(self.arrange_things(cx));
        }
        let parts = footprints_of(&things);
        if kinds.only_parts() && self.view != View::Schematic {
            out.extend(self.layout_needs_section(&parts, window, cx));
        }
        // What is chosen for parts reaches each of them, but not those in a group, which is changed as one.
        if kinds.only_parts() && things.len() > 1 && !self.has_groups() {
            out.extend(self.parts_together(&parts, window, cx));
        }
        // As with one part, nothing is moved on the board from a sheet.
        if self.view != View::Schematic {
            out.extend(self.places_together(&kinds, window, cx));
        }
        if !parts.is_empty() {
            out.push(self.selected_part_groups(&parts, window, cx));
        }
        // The texts of a part stay on their layers, so there is nothing to say or change for them alone.
        let has_layers = things.iter().any(|i| !matches!(i, Item::Property(..)));
        if has_layers && kinds.tracks + kinds.drawings + kinds.areas + kinds.texts + kinds.dimensions > 0 {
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
            out.extend(self.nets_of_selection(&nets, window, cx));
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
            _ if kinds.only_parts() => self.parts_heading(self.called(&footprints_of(things)), buttons),
            _ => self.heading(format!("{} selected", kinds.count()), kinds.in_words(), buttons),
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

    /// The buttons that line things up, right below the name of what is selected.
    pub(super) fn arrange_things(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings.layout.has(Part::Properties, "Arrange") {
            return None;
        }
        let theme = &self.theme;
        let arrange = div()
            .debug_selector(|| "arrange".into())
            .flex()
            .flex_none()
            .justify_between()
            .px(px(8.))
            .pb(px(8.))
            .children(icons::ALIGN.iter().map(|(id, body)| {
                let name = index(id).map_or("", |i| COMMANDS[i].title);
                let ready = self.is_available(id);
                let about = self.about_command(id, name);
                let id = *id;
                press(id, name, theme)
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
                    .tooltip(tip(theme, about, self.keys.text(id)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
            }))
            .into_any_element();
        Some(arrange)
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
        if kinds.tracks + kinds.drawings + kinds.dimensions > 0 {
            body.push(self.figure_row(Figure::Width, window, cx));
        }
        if self.figure_of_selection(Figure::Radius).is_some() {
            body.push(self.figure_row(Figure::Radius, window, cx));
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
    fn nets_of_selection(&mut self, nets: &[NetId], window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        let ids: Vec<NetId> = on_nets.iter().map(|on| on.0).collect();
        let mut out = self.net_choices(&ids, window, cx);
        out.push(self.section("On nets", on_nets.len().to_string(), rows, window, cx));
        out
    }
}

fn footprints_of(things: &[Item]) -> Vec<usize> {
    let part = |thing: &Item| match thing {
        Item::Footprint(n) => Some(*n as usize),
        _ => None,
    };
    things.iter().filter_map(part).collect()
}
