//! The properties panel while a tool that draws on the board is in hand: what the next one will be, its net or layer,
//! the size of a hole, and the keys worth knowing.

use ecad_edit::{Command, Item, Setting, join_gently};
use ecad_model::{LayerId, LayerSet, NetId, Zone};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Window, div, prelude::*};

use super::choices::NEXT;
use crate::{
    editing::boxes::Figure,
    overlays::FoundKind,
    sheet_shapes::SHEET_SHAPE,
    widgets::{
        opens, row_chooser,
        rows::{named, pairs, row},
        tick,
    },
    workspace::{Selection, Workspace},
};

/// The keys while an outline is drawn, with what each does. The second one is filled in by tool.
const KEYS: [(&str, &str); 5] = [
    ("Space", "Flip corner"),
    (NEXT, ""),
    ("Backspace", "Undo last corner"),
    ("Enter", "Close the outline"),
    ("Esc", "Cancel"),
];

impl Workspace {
    /// What the panel shows while such a tool is in hand and nothing is selected.
    pub(crate) fn outline_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if !self.draws_by_clicks() || self.selection != Selection::Nothing {
            return None;
        }
        let layer = self.layer_names(self.layers_for_area().unwrap_or_default());
        let drawn_on = self
            .drawing_layer()
            .map_or("", |l| self.design.layer_name(l))
            .to_owned();
        let (title, about) = match self.tool {
            "zone" => ("New copper area", format!("On {layer}")),
            "rulearea" => ("New rule area", format!("On {layer}")),
            "keepout" => ("New keep-out", "On every copper layer".into()),
            "shape" => ("New drawing", format!("On {drawn_on}")),
            SHEET_SHAPE => ("New drawing", "On this sheet".into()),
            "text" => ("New text", format!("On {drawn_on}")),
            "dim" => ("New dimension", format!("On {drawn_on}")),
            "hole" => ("New mounting hole", self.settings.outlines.hole_size()),
            "gridorigin" => ("Grid origin", "Where the grid starts".into()),
            "drillorigin" => (
                "Drill origin",
                "Where drill and position files are measured from".into(),
            ),
            _ => ("Board outline", "On Edge.Cuts".into()),
        };
        let mut out = vec![self.heading(title, about, vec![])];
        match self.tool {
            "zone" => {
                out.push(self.next_area_net(window, cx));
                out.push(self.next_area_layers(window, cx));
            }
            "rulearea" => {
                out.push(self.next_area_layers(window, cx));
                out.push(self.next_forbidden(window, cx));
            }
            "shape" | "text" => out.push(self.next_layer(window, cx)),
            SHEET_SHAPE => out.extend(self.looks_section(window, cx)),
            "dim" => {
                out.push(self.next_layer(window, cx));
                out.extend(self.next_dimension_sections(window, cx));
            }
            "hole" => {
                let size = self.figure_row(Figure::HoleSize, window, cx);
                out.push(self.section("Hole", "", vec![size], window, cx));
            }
            _ => {}
        }
        let keys = self
            .outline_keys()
            .map(|(keys, what)| row(keys, what))
            .collect::<Vec<_>>();
        if !keys.is_empty() {
            let keys = pairs(&self.theme, keys);
            out.push(self.section("While drawing", "", vec![keys], window, cx));
        }
        Some(out)
    }

    fn next_area_net(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let net = match self.area_net() {
            NetId::NONE => "No net".to_owned(),
            net => self.design.net_name(net).to_owned(),
        };
        let button = row_chooser("newareanet", "Net", net, &self.theme);
        let button = opens(button, cx, |this, _, window, cx| {
            this.open_palette(Some(FoundKind::AreaNet), window, cx)
        });
        let row = named(&self.theme, "Net", div().child(button));
        self.section("Copper", "", vec![row.into_any_element()], window, cx)
    }

    fn next_area_layers(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let choose = |this: &mut Self, layers, cx: &mut Context<Self>| {
            this.outlines.area_layers = this.active_copper().map(|active| (active, layers));
            cx.notify();
        };
        let switches = self.layer_switches(self.layers_for_area().unwrap_or_default(), choose, cx);
        self.section("Layers", "", vec![switches], window, cx)
    }

    fn next_forbidden(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let choose = |this: &mut Self, forbids, cx: &mut Context<Self>| {
            this.outlines.forbids = Some(forbids);
            cx.notify();
        };
        let switches = self.forbidden_switches(self.next_forbids(), choose, cx);
        self.section("Keeps out", "", vec![switches], window, cx)
    }

    /// The names of layers, one after the other.
    pub(super) fn layer_names(&self, layers: LayerSet) -> String {
        let names: Vec<&str> = layers.iter().map(|layer| self.design.layer_name(layer)).collect();
        names.join(", ")
    }

    /// The layer of the next drawing or text, and whether a drawing is filled.
    fn next_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let pick = |this: &mut Workspace, layer: LayerId, cx: &mut Context<Workspace>| {
            match this.tool {
                "dim" => this.outlines.dimension_layer = Some(layer),
                _ => this.outlines.layer = Some(layer),
            }
            cx.notify();
        };
        let mut body = vec![self.layer_chooser("newlayer", self.drawing_layer(), false, cx, pick)];
        let fillable = self.settings.outlines.shape.clicks() != Some(3) && !self.draws_lines();
        if self.tool == "shape" && fillable {
            let filled = self.settings.outlines.filled;
            let tick = tick("newfilled", "Filled", filled, &self.theme).on_click(cx.listener(move |this, _, _, cx| {
                this.choose_outline(cx, |choices| choices.filled = !filled);
            }));
            body.push(tick.into_any_element());
        }
        self.section("Drawn on", "", body, window, cx)
    }

    /// The keys worth knowing for the tool in hand. What is made by a few clicks has no corners to turn or take back.
    pub(crate) fn outline_keys(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let next = match self.tool {
            "outline" | "shape" | SHEET_SHAPE => "Next shape",
            "hole" => "Next size",
            "dim" => "Next type",
            _ => "Next corner style",
        };
        let lines = self.draws_shape() && self.draws_lines();
        let shown: &[usize] = match self.tool {
            "text" | "gridorigin" | "drillorigin" => &[],
            "partroom" => &[4],
            "hole" => &[1],
            _ if self.draws_box() => &[1, 4],
            _ => &[0, 1, 2, 3, 4],
        };
        shown.iter().map(move |&i| match i {
            1 => (NEXT, next),
            3 if lines => ("Enter", "End the lines"),
            _ => KEYS[i],
        })
    }

    /// Gives the copper area that is selected another net, or the next one that is drawn.
    pub(crate) fn give_area_net(&mut self, net: NetId, cx: &mut Context<Self>) {
        match self.selection.things()[..] {
            [item @ Item::Zone(n)] => {
                let mut commands = vec![Command::Set {
                    items: vec![item],
                    to: Setting::Net(net),
                }];
                if let Some(zone) = self.design.board.zones.get(n as usize) {
                    let zone = Zone {
                        net,
                        ..(**zone).clone()
                    };
                    commands.extend(join_gently(&self.design.board, &zone));
                }
                self.edit_as(&commands, "Change properties", cx);
            }
            _ => {
                self.outlines.net = net;
                cx.notify();
            }
        }
    }
}
