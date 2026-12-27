//! The page of the layer stack: what the board is made of, from top to bottom.
//!
//! - `section`: the drawing of the board cut through; `layers`: the table beside it, a row for every sheet
//! - `impedance`: the table of the widths that give an impedance on every layer; `widths`: working them out
//! - `spans`: the table of the layers that vias may run between; `new_span`: adding one; `bars`: the same beside the drawing
//! - `via_rules`: what vias of each kind get and may be, and whether vias may be in pads
//! - `pairs`: adding and removing copper layers, two at a time
//! - `standards`: taking the standard stackup of a board maker
//! - `figures`: the boxes that figures are typed in; `materials`: what insulation can be made of
//! - `steps`: making a change to the stack

mod bars;
mod figures;
mod impedance;
mod layers;
mod materials;
mod new_span;
mod pairs;
mod section;
mod spans;
mod standards;
mod steps;
#[cfg(test)]
mod tests;
mod via_rules;
mod widths;

use ecad_edit::{StackEdit, is_symmetric};
use ecad_model::{Nm, StackKind, StackLayer, ViaSpan};
use gpui::{Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::typed::TypedBoxes,
    panels::section::scroller,
    widgets::{button, tabs, tick},
    workspace::Workspace,
};
use figures::Figure;
pub(crate) use via_rules::ratio_in_words;
use widths::Widths;

/// How far a finished board may be from the thickness ordered, as a share of it: IPC-6012, where the drawing says
/// nothing else.
const THICKNESS_TOLERANCE: f64 = 0.1;

/// How wide the program's window has to be for the drawing and a whole table side by side.
const ROOM_FOR_BOTH: f32 = 1180.;

/// The tables that can stand beside the drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Layers,
    Impedance,
    Spans,
    ViaRules,
}

const TABS: [(Tab, &str); 4] = [
    (Tab::Layers, "Layers"),
    (Tab::Impedance, "Impedance"),
    (Tab::Spans, "Via spans"),
    (Tab::ViaRules, "Via rules"),
];

/// What the page shows and how, which is not part of the design.
pub(crate) struct StackPage {
    tab: Tab,
    /// The sheet that is picked, by its place in the stack.
    chosen: usize,
    /// The via span that is picked.
    span: Option<ViaSpan>,
    /// The one that is being put together, until it is added.
    new_span: Option<ViaSpan>,
    /// What is changed in one half of the board is changed in the other.
    keep_symmetric: bool,
    to_scale: bool,
    /// There is no room for the drawing, so there is the table alone.
    narrow: bool,
    /// Goes up when the stack is another one, so that no box keeps what was typed for the last.
    version: u64,
    boxes: TypedBoxes<Figure>,
    widths: Widths,
}

impl Default for StackPage {
    fn default() -> Self {
        Self {
            tab: Tab::default(),
            chosen: 0,
            span: None,
            new_span: None,
            keep_symmetric: true,
            to_scale: false,
            narrow: false,
            version: 0,
            boxes: TypedBoxes::default(),
            widths: Widths::default(),
        }
    }
}

impl StackPage {
    /// The stack is another one.
    pub(crate) fn restacked(&mut self) {
        self.version += 1;
    }

    /// The via spans are what a finding of the checks is about.
    pub(crate) fn show_spans(&mut self) {
        self.tab = Tab::Spans;
    }

    /// The via rules are what a finding of the checks is about.
    pub(crate) fn show_via_rules(&mut self) {
        self.tab = Tab::ViaRules;
    }
}

impl Workspace {
    pub(super) fn stack_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.design.board.stackup.is_empty() {
            return self.no_stack(cx);
        }
        self.stack_page.narrow = f32::from(window.viewport_size().width) < ROOM_FOR_BOTH;
        let scroll = self.scroll("setup");
        let (table, titles) = match self.stack_page.tab {
            Tab::Layers => (self.layers_table(window, cx).into_any_element(), layers::TITLES),
            Tab::Impedance => (self.impedance_table(window, cx), impedance::TITLES),
            Tab::Spans => (self.spans_table(cx), layers::TITLES),
            Tab::ViaRules => (self.via_rules_table(window, cx), layers::TITLES),
        };
        let drawing = (!self.stack_page.narrow).then(|| self.cut_through(cx));
        let body = div()
            .id("stack")
            .flex()
            .items_start()
            .pl(px(20.))
            .pr(px(24.))
            .pb(px(12.))
            .children(drawing.map(|drawing| div().flex_none().pt(px(titles)).child(drawing)))
            .child(table);
        div()
            .flex()
            .flex_col()
            .child(self.stack_tools(cx))
            .child(scroller("setupPage", &scroll, body).flex_1().min_h_0())
            .child(self.stack_foot(window, cx))
    }

    /// The board's file says nothing of its layers.
    fn no_stack(&self, cx: &mut Context<Self>) -> Div {
        let page = div()
            .px(px(24.))
            .pt(px(8.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.));
        if !self.design.has_board {
            return page.child("No board open.");
        }
        let start = button("start stack", "Start a layer stack", &self.theme)
            .debug_selector(|| "start stack".into())
            .on_click(cx.listener(|this, _, _, cx| this.change_stack(StackEdit::Start, cx)));
        page.child(div().max_w(px(460.)).text_color(self.theme.ink2).child(
            "This board has no layer stack. Take a board maker's standard stackup, or start one with evenly spaced \
             layers at the current board thickness.",
        ))
        .child(div().flex().gap(px(8.)).child(self.standards_button(cx)).child(start))
    }

    fn stack_tools(&self, cx: &mut Context<Self>) -> Div {
        let (page, theme) = (&self.stack_page, &self.theme);
        let symmetric =
            tick("symmetric", "Keep symmetric", page.keep_symmetric, theme).on_click(cx.listener(|this, _, _, cx| {
                this.stack_page.keep_symmetric ^= true;
                cx.notify();
            }));
        let scale = tick("to scale", "Draw to scale", page.to_scale, theme).on_click(cx.listener(|this, _, _, cx| {
            this.stack_page.to_scale ^= true;
            cx.notify();
        }));
        let on = TABS.iter().position(|tab| tab.0 == page.tab);
        let names = TABS.map(|tab| tab.1);
        let tabs = tabs("stackTabs", "Tables", names, on, theme, cx, |this, i, _, cx| {
            this.stack_page.tab = TABS[i].0;
            cx.notify();
        });
        let is_table = page.tab == Tab::Layers;
        let symmetric = is_table.then(|| div().flex().child(symmetric.flex_none()));
        let limit = (page.tab == Tab::Spans).then(|| div().flex().child(self.limit_tick(cx)));
        let pairs = is_table.then(|| self.pair_buttons(cx).child(self.standards_button(cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(38.))
            .gap(px(28.))
            .pl(px(20.))
            .pr(px(24.))
            .pb(px(8.))
            .child(tabs.ml(px(-10.)))
            .children(pairs)
            .child(div().flex_1())
            .children(symmetric)
            .children(limit)
            .when(!page.narrow, |s| s.child(div().flex().child(scale.flex_none())))
    }

    /// What is wrong with what was typed, and whether the board is as thick as ordered.
    fn stack_foot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let ordered = self.stack_box(Figure::Ordered, window, cx);
        let (theme, stack) = (&self.theme, &self.design.board.stackup);
        let wrong = self.stack_page.boxes.first_wrong().map(str::to_owned);
        let (said, ink) = match wrong {
            Some(why) => (why, theme.err),
            None if self.editing.is_relayering() => ("Updating the board's layers…".to_owned(), theme.ink3),
            None if matches!(self.stack_page.tab, Tab::Spans | Tab::ViaRules) => {
                let (words, is_warning) = match self.stack_page.tab {
                    Tab::Spans => self.say_of_spans(),
                    _ => self.say_of_via_rules(),
                };
                (words, if is_warning { theme.warn } else { theme.ink3 })
            }
            None if !is_symmetric(stack) => (
                "The stack isn't symmetric, so the board may warp during soldering.".to_owned(),
                theme.warn,
            ),
            None => ("Changes apply immediately and can be undone.".to_owned(), theme.ink3),
        };
        let verdict = self.simulation.setup.ordered_thickness.map(|ordered| {
            let (text, fits) = against_order(total(stack), ordered, |v| self.unit().full(v as f64, 2));
            div().text_color(if fits { theme.ok } else { theme.warn }).child(text)
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(50.))
            .pl(px(20.))
            .pr(px(24.))
            .border_t_1()
            .border_color(theme.line)
            .child(div().flex_1().min_w_0().text_color(ink).child(said))
            .children(verdict)
            .child(
                div()
                    .text_color(theme.ink3)
                    .child(format!("Target thickness, {}", self.unit().name())),
            )
            .child(ordered.w(px(72.)))
    }
}

fn total(stack: &[StackLayer]) -> Nm {
    stack.iter().map(|sheet| sheet.thickness).sum()
}

/// How the thickness fits what was ordered, in words, and whether it does.
fn against_order(is: Nm, ordered: Nm, show: impl Fn(Nm) -> String) -> (String, bool) {
    let off = is - ordered;
    if off.abs() as f64 <= ordered as f64 * THICKNESS_TOLERANCE {
        return (format!("{} is within ±10 %", show(is)), true);
    }
    let side = if off > 0 { "thick" } else { "thin" };
    (format!("{} is {} too {side}", show(is), show(off.abs())), false)
}

/// The sheets that have a thickness. Print and paste are listed in the file without one.
fn sheets(stack: &[StackLayer]) -> impl Iterator<Item = (usize, &StackLayer)> {
    stack.iter().enumerate().filter(|(_, sheet)| sheet.thickness > 0)
}

/// What to call a sheet.
fn name_of(sheet: &StackLayer) -> String {
    match sheet.kind {
        StackKind::Core | StackKind::Prepreg => {
            // KiCad writes "dielectric 1".
            let mut letters = sheet.name.chars();
            let first = letters.next().map(|c| c.to_uppercase().to_string());
            first.unwrap_or_default() + letters.as_str()
        }
        _ => sheet.name.to_string(),
    }
}
