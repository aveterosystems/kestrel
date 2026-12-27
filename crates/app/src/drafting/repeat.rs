//! Drawing the last thing once more, a step further down and with its number counted up.
//!
//! How far it goes, that names count up, and that a symbol follows the pointer instead is as in KiCad's
//! `eeschema/tools/sch_edit_tool.cpp` (RepeatDrawItem).

use ecad_edit::schematic::{Command, New};
use ecad_model::{Label, LabelKind, Point, WireKind};
use ecad_nets::is_bus;
use gpui::{App, Context};

use crate::{
    drafting::{
        Template,
        fresh::{next_name, without_wires},
    },
    drawings::schematic::GRID,
    workspace::Workspace,
};

const STEP: Point = Point::new(0, 2 * GRID);

impl Workspace {
    /// Keeps what was drawn, to repeat it. A pin of a sheet is on an edge, where a step may lead off it.
    pub(super) fn remember_drawn(&mut self, command: &Command) {
        if let Command::Add { new, .. } = command {
            let one = new.first().filter(|one| !matches!(one, New::SheetPin { .. }));
            self.drafting.last = one.cloned();
        }
    }

    pub(super) fn repeat_last(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self.drafting.last.clone() else { return };
        let next = match last {
            New::Symbol(symbol) => {
                self.tool = if symbol.def.power { "power" } else { "symbol" };
                return self.carry_fresh(Template::Symbol(symbol).next(None), cx);
            }
            New::NoConnect(at) => return self.left_open(at + STEP, cx),
            New::Wire { kind, path } => New::Wire {
                kind,
                path: path.into_iter().map(|at| at + STEP).collect(),
            },
            New::Label(label) => New::Label(Label {
                text: next_name(&label.text).into(),
                at: label.at + STEP,
                ..label
            }),
            New::BusEntry(from, to) => New::BusEntry(from + STEP, to + STEP),
            New::Text(mut text) => {
                text.at = text.at + STEP;
                New::Text(text)
            }
            New::TextBox { mut text, outline } => {
                text.at = text.at + STEP;
                New::TextBox { text, outline }
            }
            _ => return,
        };
        if let New::Label(label) = &next
            && !self.has_what_it_names(label, cx)
        {
            return self.flash(format!("No wire or pin for {}.", label.text), cx);
        }
        let is_bus = matches!(
            next,
            New::Wire {
                kind: WireKind::Bus,
                ..
            }
        );
        let Some(change) = self.draft(&self.adding(next), cx) else {
            return;
        };
        let put = without_wires(&change.added);
        self.selection = self.selection_of(&put);
        match put.is_empty() {
            true => self.flash(if is_bus { "Bus placed." } else { "Wire placed." }, cx),
            false => self.say_placed(&put, cx),
        }
    }

    /// Whether a label would name something at its place. Those that lead elsewhere can stand by themselves.
    fn has_what_it_names(&self, label: &Label, cx: &App) -> bool {
        let kind = if is_bus(&label.text) {
            WireKind::Bus
        } else {
            WireKind::Wire
        };
        let landing = self.lands_on(label.at, kind, cx);
        label.kind != LabelKind::Local || landing.at == label.at && landing.joins.is_some()
    }
}
