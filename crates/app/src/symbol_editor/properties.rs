//! The symbol editor in the properties panel: the symbol itself, its units and its findings when nothing is
//! selected, and otherwise what can be changed about the selection, kind by kind.

use ecad_check::symbol::Subject;
use ecad_edit::symbol::{Command, Item, MANDATORY, Setting, SymbolSetting};
use gpui::{AnyElement, Context, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    library_editor::shape_kind_name,
    panels::section::wrapped_line,
    symbol_editor::{
        Field,
        choices::{fill_name, same},
    },
    widgets::{button, tick},
    workspace::Workspace,
};

impl Workspace {
    /// What the properties panel holds while the symbol editor is in front.
    pub(crate) fn symbol_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(editor) = self.symbol.open.as_deref() else {
            return vec![];
        };
        let selection = editor.selection.clone();
        if selection.is_empty() {
            return self.whole_symbol_properties(window, cx);
        }
        let count = |is: fn(&Item) -> bool| selection.iter().filter(|i| is(i)).count();
        let pins = count(|i| matches!(i, Item::Pin(..)));
        let shapes = count(|i| matches!(i, Item::Shape(..)));
        let texts = count(|i| matches!(i, Item::Text(..) | Item::Field(_)));
        let buttons = vec![
            self.command_button("rotate", "Rotate", cx),
            self.command_button("duplicate", "Duplicate", cx),
            self.command_button("delete", "Delete", cx),
        ];
        let mut out = vec![self.heading(self.symbol_selection_title(&selection), "", buttons)];
        out.push(self.symbol_place_section(window, cx));
        if pins == selection.len() {
            out.push(self.pin_section(pins, window, cx));
            out.extend(self.alternates_section(window, cx));
            if pins == 1 {
                out.push(self.pin_row_section(window, cx));
            }
        }
        if shapes == selection.len() {
            out.push(self.symbol_drawing_section(window, cx));
        }
        if texts == selection.len() {
            out.push(self.symbol_text_section(&selection, window, cx));
        }
        out
    }

    /// The symbol itself: its name, what it is, its units and what is wrong with it.
    fn whole_symbol_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(editor) = self.symbol.open.as_deref() else {
            return vec![];
        };
        let state = if editor.has_changes() { "Edited" } else { "Saved" };
        let library = editor
            .file
            .as_deref()
            .and_then(|f| f.file_name())
            .map(|f| f.to_string_lossy().into_owned());
        let mut about = library.map_or_else(|| "Not saved yet".to_owned(), |l| format!("{l} · {state}"));
        if let Some(base) = &editor.base {
            about = format!("Extends {base} · {about}");
        }
        let buttons = vec![
            self.command_button("save", "Save", cx),
            self.command_button("saveas", "Save as", cx),
            self.command_button("sym-close", "Close", cx),
        ];
        let draws = editor.draws();
        let mut out = vec![self.heading(editor.name(), about, buttons)];
        out.push(self.symbol_section(window, cx));
        if draws {
            out.push(self.units_section(window, cx));
        }
        out.push(self.symbol_findings_section(window, cx));
        out
    }

    /// The name, other symbols of the library, and what is said of the symbol as a whole.
    fn symbol_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.symbol.open.as_deref() else {
            return div().into_any_element();
        };
        let s = editor.history.symbol().clone();
        let (names, name, draws) = (editor.names.len(), editor.name(), editor.draws());
        let theme = self.theme.clone();
        let mut body = vec![self.symbol_boxes(&[Field::Name], window, cx).into_any_element()];
        if names > 1 {
            let chooser = self.choice_box("sym-other", "Go to", name, cx, |this| this.other_symbol_lines());
            body.push(chooser.mb(px(6.)).into_any_element());
        }
        let flag = |id: &'static str, words: &'static str, on: bool, to: SymbolSetting| {
            let command = Command::Symbol(to);
            tick(id, words, on, &theme)
                .on_click(cx.listener(move |this, _, _, cx| this.edit_symbol_with(&command, cx)))
                .into_any_element()
        };
        if draws {
            body.push(flag(
                "sym-power",
                "Power symbol",
                s.power,
                SymbolSetting::Power(!s.power),
            ));
            body.push(flag(
                "sym-numbers",
                "Show pin numbers",
                s.show_pin_numbers,
                SymbolSetting::PinNumbersShown(!s.show_pin_numbers),
            ));
            body.push(flag(
                "sym-names",
                "Show pin names",
                s.show_pin_names,
                SymbolSetting::PinNamesShown(!s.show_pin_names),
            ));
            body.push(flag(
                "sym-bom",
                "In the parts list",
                s.in_bom,
                SymbolSetting::InBom(!s.in_bom),
            ));
            body.push(flag(
                "sym-board",
                "On the board",
                s.on_board,
                SymbolSetting::OnBoard(!s.on_board),
            ));
            body.push(
                div()
                    .mt(px(6.))
                    .child(self.symbol_boxes(&[Field::NameOffset], window, cx))
                    .into_any_element(),
            );
        }
        let add = button("sym-add-field", "Add field", &theme)
            .on_click(cx.listener(|this, _, _, cx| this.edit_symbol_with(&Command::AddField("Field".into()), cx)));
        body.push(div().mt(px(6.)).child(add).into_any_element());
        self.section("Symbol", "", body, window, cx)
    }

    /// The other symbols of the library, to go to.
    fn other_symbol_lines(&self) -> Vec<crate::overlays::MenuLine> {
        let Some(editor) = self.symbol.open.as_deref() else {
            return vec![];
        };
        let now = editor.name();
        let line = |name: &String| {
            let to = name.clone();
            crate::overlays::MenuLine::new(
                gpui::SharedString::from(name.clone()),
                move |this: &mut Workspace, window, cx| this.go_to_symbol(to.clone(), window, cx),
            )
            .on(*name == now)
        };
        editor.names.iter().map(line).collect()
    }

    /// What the checks found, each line selecting what it is about.
    fn symbol_findings_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.symbol.open.as_deref() else {
            return div().into_any_element();
        };
        let fresh = editor.checked == Some(editor.history.version());
        let row = self.row_height();
        let lines = (0usize..).zip(&editor.findings).filter(|_| fresh).map(|(n, finding)| {
            let items: Vec<Item> = finding
                .subjects
                .iter()
                .map(|subject| match *subject {
                    Subject::Pin(u, k) => Item::Pin(u as u32, k as u32),
                    Subject::Field(k) => Item::Field(k as u32),
                })
                .collect();
            let unit = items
                .iter()
                .find_map(|i| i.unit())
                .and_then(|u| editor.history.symbol().units.get(u as usize));
            let unit = unit.map(|u| u.unit).filter(|u| *u > 0);
            let line = wrapped_line(("finding", n), finding.text.clone(), row, &self.theme);
            line.on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.symbol.open.as_deref_mut() {
                    // What a finding is about is shown first, so that it can be seen to be selected.
                    editor.unit = unit.unwrap_or(editor.unit);
                    editor.selection = items.clone();
                }
                this.symbol_changed(cx);
            }))
        });
        let lines: Vec<_> = lines.collect();
        let note = match (fresh, lines.len()) {
            (false, _) => "Checking…".to_owned(),
            (true, 0) => "None".to_owned(),
            (true, n) => n.to_string(),
        };
        let body = match lines.is_empty() {
            true => vec![
                div()
                    .text_color(self.theme.ink3)
                    .child(if fresh { "Nothing found." } else { "" })
                    .into_any_element(),
            ],
            false => vec![Self::wide_rows(lines)],
        };
        self.section("Checks", note, body, window, cx)
    }

    fn symbol_selection_title(&self, selection: &[Item]) -> String {
        let Some(editor) = self.symbol.open.as_deref() else {
            return String::new();
        };
        let s = editor.history.symbol();
        let unit = |u: u32| s.units.get(u as usize);
        match *selection {
            [Item::Pin(u, k)] => unit(u)
                .and_then(|d| d.pins.get(k as usize))
                .map_or("Pin".into(), |p| format!("Pin {}", p.number)),
            [Item::Shape(u, k)] => unit(u)
                .and_then(|d| d.shapes.get(k as usize))
                .map_or("", |d| shape_kind_name(&d.kind))
                .to_owned(),
            [Item::Text(..)] => "Text".to_owned(),
            [Item::Field(k)] => s
                .properties
                .get(k as usize)
                .map_or("Field".to_owned(), |p| p.name.to_string()),
            _ => format!("{} selected", selection.len()),
        }
    }

    /// Where the selection is.
    fn symbol_place_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = vec![self.symbol_boxes(&[Field::X, Field::Y], window, cx).into_any_element()];
        self.section("Place", "", body, window, cx)
    }

    /// The width and fill of the selected drawings.
    fn symbol_drawing_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shapes: Vec<_> = self
            .symbol
            .open
            .as_deref()
            .map(|e| e.selected_shapes().into_iter().cloned().collect())
            .unwrap_or_default();
        let fill = same(&shapes, |s| fill_name(s.fill));
        let chooser = self.choice_box("sym-fill", "Fill", fill, cx, |this| this.fill_lines());
        let body = vec![
            self.symbol_boxes(&[Field::Width], window, cx).into_any_element(),
            chooser.into_any_element(),
        ];
        self.section("Drawing", "", body, window, cx)
    }

    /// What the selected texts and fields say, their size, angle and whether they are shown.
    fn symbol_text_section(&mut self, selection: &[Item], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body = vec![self.symbol_boxes(&[Field::Text], window, cx).into_any_element()];
        body.push(
            self.symbol_boxes(&[Field::TextSize, Field::Angle], window, cx)
                .into_any_element(),
        );
        let s = self.symbol.open.as_deref().map(|e| e.history.symbol().clone());
        let own_field = |item: &Item| match (item, &s) {
            (Item::Field(k), Some(s)) => s
                .properties
                .get(*k as usize)
                .is_some_and(|f| !MANDATORY.contains(&&*f.name)),
            _ => false,
        };
        if let [item] = selection
            && own_field(item)
        {
            body.insert(0, self.symbol_boxes(&[Field::Label], window, cx).into_any_element());
        }
        if selection.iter().all(|i| matches!(i, Item::Field(_))) {
            let shown = |item: &Item| match (item, &s) {
                (Item::Field(k), Some(s)) => s.properties.get(*k as usize).is_some_and(|f| f.text.visible),
                _ => false,
            };
            let on = selection.iter().all(shown);
            let tick = tick("field-visible", "Shown", on, &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.set_on_symbol_selection(Setting::Visible(!on), cx)));
            body.push(tick.into_any_element());
        }
        self.section("Text", "", body, window, cx)
    }
}
