//! Naming nets with labels, renaming them, and texts that mean nothing to a net.

use ecad_edit::schematic::{Command, New, Setting, SheetItem};
use ecad_model::{HAlign, Label, LabelKind, Point, PortShape, SchText, TextStyle, VAlign};
use ecad_nets::{Item, Page, unescape};
use gpui::{Context, Window};

use crate::{
    drafting::Template,
    drawings::schematic::GRID,
    editing::places::snapped,
    sheet_tools::{naming::Naming, snap::way_off},
    workspace::Workspace,
};

impl Workspace {
    /// Asks for the name of what was clicked, or for another one if it was a label.
    pub(super) fn label_pressed(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        if self.rename_at(at, window, cx) {
            return;
        }
        let landing = self.click_lands(at, cx);
        let kind = match self.tool {
            "global" => LabelKind::Global(PortShape::Bidirectional),
            "port" => LabelKind::Hierarchical(PortShape::Bidirectional),
            _ => LabelKind::Local,
        };
        if kind == LabelKind::Local && landing.joins.is_none() {
            return self.flash("Click a wire to name it.", cx);
        }
        let label = self.label_at(landing.at, kind);
        self.ask_name(landing.at, "", Naming::Label(label), window, cx);
    }

    /// A label without a name yet that stands well at a place: along a wire, or off its end if it is a flag.
    fn label_at(&self, at: Point, kind: LabelKind) -> Label {
        let page = Page::new(&self.design.schematic, self.sheet);
        let (off, upright) = page.map_or((None, false), |page| way_off(&page, at));
        let is_local = kind == LabelKind::Local;
        // Up and to the right are the ways a text runs by itself.
        let runs_on = off.is_none_or(|off| off.x > 0 || off.y < 0);
        // A plain label stands on its wire, and so runs back from the end of it.
        let on_wire = is_local && off.is_some();
        let left = runs_on != on_wire;
        Label {
            kind,
            text: "".into(),
            at,
            angle: if upright { 90. } else { 0. },
            style: TextStyle {
                h: if left { HAlign::Left } else { HAlign::Right },
                v: if is_local { VAlign::Bottom } else { VAlign::Middle },
                ..usual_style()
            },
            properties: vec![],
            src: None,
        }
    }

    /// Puts a label down, and lets the next one follow the pointer.
    pub(super) fn name_net(&mut self, label: Label, name: &str, cx: &mut Context<Self>) -> bool {
        let label = Label {
            text: name.into(),
            ..label
        };
        if self.draft(&self.adding(New::Label(label.clone())), cx).is_none() {
            return false;
        }
        let board = if self.design.has_board {
            " The board keeps its own nets until you update it."
        } else {
            ""
        };
        self.flash(format!("Named {name}.{board}"), cx);
        self.carry_fresh(Template::Label(label).next(None), cx);
        true
    }

    pub(super) fn carry_label(&mut self, label: Label, name: &str, cx: &mut Context<Self>) -> bool {
        let text = name.into();
        self.carry_fresh(Template::Label(Label { text, ..label }), cx);
        true
    }

    /// Asks for another name for the label that follows the pointer. False when none does.
    pub(crate) fn rename_carried(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let carried = self.drafting.carried.as_ref();
        let Some(Template::Label(label)) = carried.and_then(|c| c.template.clone()) else {
            return false;
        };
        let at = self.pointer_on_sheet().unwrap_or(label.at);
        self.put_back_on_sheet(cx);
        let name = label.text.to_string();
        self.ask_name(at, &name, Naming::Next(label), window, cx);
        true
    }

    /// Asks for another name for the label at a place. False when there is none.
    pub(crate) fn rename_at(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Item::Label(n)) = self.sheet_thing(at, cx) else {
            return false;
        };
        let schematic = &self.design.schematic;
        let sheet = schematic.instances[self.sheet].sheet;
        let Some(label) = schematic.sheets[sheet].labels.get(n as usize).cloned() else {
            return false;
        };
        if label.kind == LabelKind::Directive {
            return false;
        }
        let same = self.saying_the_same(&label, sheet);
        self.ask_name(label.at, &unescape(&label.text), Naming::Rename(same), window, cx);
        true
    }

    /// Every label that names the same net by the same words: on its sheet, or anywhere for a global one. With a
    /// label that leads to the sheet above go the pins it leads to.
    fn saying_the_same(&self, label: &Label, sheet: usize) -> Vec<SheetItem> {
        let is_kind = |kind: LabelKind| std::mem::discriminant(&kind) == std::mem::discriminant(&label.kind);
        let is_global = matches!(label.kind, LabelKind::Global(_));
        let is_port = matches!(label.kind, LabelKind::Hierarchical(_));
        let schematic = &self.design.schematic;
        let file = &schematic.sheets[sheet].file;
        let mut all = vec![];
        for (number, other) in schematic.sheets.iter().enumerate() {
            let mut add = |item| {
                all.push(SheetItem {
                    sheet: number as u32,
                    item,
                })
            };
            if number == sheet || is_global {
                let labels = (0..).zip(other.labels.iter());
                let same = labels.filter(|(_, l)| is_kind(l.kind) && l.text == label.text);
                same.for_each(|(n, _)| add(Item::Label(n)));
            }
            let children = (0..).zip(other.children.iter());
            for (n, child) in children.filter(|(_, child)| is_port && child.file == *file) {
                let pins = (0..).zip(&child.pins).filter(|(_, pin)| pin.text == label.text);
                pins.for_each(|(k, _)| add(Item::SheetPin(n, k)));
            }
        }
        all
    }

    pub(super) fn rename_labels(&mut self, labels: Vec<SheetItem>, name: &str, cx: &mut Context<Self>) -> bool {
        let count = labels.len();
        let command = Command::Set {
            items: labels,
            to: Setting::Text(name.into()),
        };
        // The same name again is no change, and no reason to go on asking.
        if self.draft(&command, cx).is_some() {
            let many = if count > 1 {
                format!(" It stands on {count} labels.")
            } else {
                String::new()
            };
            self.flash(format!("Renamed to {name}.{many}"), cx);
        }
        true
    }

    pub(super) fn ask_for_text(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_name(snapped(at, GRID), "", Naming::Text, window, cx);
    }

    pub(super) fn add_text(&mut self, at: Point, text: &str, cx: &mut Context<Self>) -> bool {
        let text = SchText {
            text: text.into(),
            at,
            angle: 0.,
            style: TextStyle {
                h: HAlign::Left,
                v: VAlign::Bottom,
                ..usual_style()
            },
            visible: true,
            boxed: None,
            src: None,
        };
        self.draft(&self.adding(New::Text(text)), cx).is_some()
    }
}

/// Letters as high as a step of the grid, as KiCad has them.
pub(super) fn usual_style() -> TextStyle {
    TextStyle {
        size: (GRID, GRID),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Centre,
        v: VAlign::Middle,
        face: None,
    }
}
