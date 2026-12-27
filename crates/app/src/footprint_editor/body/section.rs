//! The 3D body in the properties panel: what the model is, the solids and pins it is made of, the one that is selected,
//! and what is wrong with it.

use ecad_make::body::{DIRECTIONS, Edge, Form, Length, Part, PinKind, Whole, Word};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{
    boxes::BodyField,
    choices::{along_name, form_name, kind_name, material_name},
    files::file_name,
    steps::is_unsaved,
};
use crate::{
    drawings::board_3d::ModelShown,
    footprint_editor::FootprintEditor,
    panels::section::list_line,
    widgets::{small_button, tick, tip},
    workspace::Workspace,
};

const LENGTH: fn(Length) -> BodyField = BodyField::Length;

impl Workspace {
    /// The model of the footprint, and all that can be done to it.
    pub(in crate::footprint_editor) fn body_sections(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(editor) = self.footprint.open.as_deref() else {
            return vec![];
        };
        let has_body = editor.body().is_some();
        let note = match (editor.model(), has_body) {
            (None, _) => "None",
            (Some(_), true) => "Solids",
            (Some(_), false) => "File",
        };
        let mut rows: Vec<AnyElement> = self.model_rows(cx);
        if has_body {
            rows.push(self.body_parts(cx));
        } else if editor_has_model(self) {
            rows.extend(self.model_boxes(window, cx));
        }
        let start = if note == "None" { "Start from" } else { "Replace with" };
        let start = self.choice_box("body-start", start, "Choose", cx, |this| this.body_start_lines());
        let add = has_body.then(|| self.choice_box("body-add", "Add", "Choose", cx, |this| this.body_add_lines()));
        rows.push(side_by_side(add.into_iter().chain([start])));
        rows.extend(self.body_buttons(cx));
        let mut all = vec![self.section("3D body", note, rows, window, cx)];
        if has_body {
            all.extend(self.body_part_section(window, cx));
            all.push(self.whole_body_section(window, cx));
        }
        all
    }

    /// The name of the model's file, or those of all if there are several to choose from, and why it isn't on show.
    fn model_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(editor) = self.footprint.open.as_deref() else {
            return vec![];
        };
        let (models, at, high) = (&editor.history.footprint().models, editor.body.at, self.row_height());
        let rows = models.iter().enumerate().map(|(n, model)| {
            let is_on = n == at && models.len() > 1;
            list_line(
                ("model of", n),
                file_name(&model.path, editor.has_changes()).to_owned(),
                "",
                is_on,
                high,
                &self.theme,
            )
            .when(is_on, |s| s.bg(self.theme.pick))
            .when(!is_unsaved(&model.path), |s| {
                s.tooltip(tip(&self.theme, model.path.to_string(), String::new()))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.footprint.open.as_deref_mut() {
                    (editor.body.at, editor.body.part) = (n, None);
                }
                this.build_body_again(cx);
                cx.notify();
            }))
        });
        let rows = Self::wide_rows(rows.collect());
        let why = self.why_no_model(cx).map(|why| {
            let why = div().mb(px(6.)).text_color(self.theme.warn).child(why);
            why.into_any_element()
        });
        std::iter::once(rows).chain(why).collect()
    }

    /// Why the 3D drawing has another model than the file.
    fn why_no_model(&self, cx: &mut Context<Self>) -> Option<String> {
        let editor = self.footprint.open.as_deref().filter(|e| e.body.is_shown)?;
        let shown = editor.body.stage.as_ref()?.model.read(cx).drawer().model_shown(0)?;
        let (failed, instead) = match shown {
            ModelShown::Own => return None,
            ModelShown::Generic(_, failed) => (failed, "A general shape is shown."),
            ModelShown::Block(failed) => (failed, "A plain block is shown."),
        };
        Some(format!("{} {instead}", failed.first()?.why))
    }

    /// The solids with their cut-outs and the pins, with their sizes. A click selects one.
    fn body_parts(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.footprint.open.as_deref() else {
            return div().into_any_element();
        };
        let (Some(body), part, high) = (editor.body(), editor.body_part(), self.row_height()) else {
            return div().into_any_element();
        };
        let told = body.told().into_iter().skip(usize::from(body.total.is_some()));
        let rows = body
            .parts()
            .into_iter()
            .zip(told)
            .enumerate()
            .map(|(n, (this_one, told))| {
                let is_on = part == Some(this_one);
                // What comes after its sizes, such as a chamfer, is in the boxes of the one that is selected.
                let size = told.size.split(", ").next().unwrap_or_default().to_owned();
                list_line(("part of body", n), told.what, size, is_on, high, &self.theme)
                    .when(is_on, |s| s.bg(self.theme.pick))
                    .debug_selector(move || format!("part of body {n}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_body_part(this_one, cx)))
            });
        Self::wide_rows(rows.collect())
    }

    /// Where a file's model is moved, turned and scaled.
    fn model_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        [BodyField::Offset, BodyField::Turn, BodyField::Scale]
            .map(|field| self.body_boxes(&[0, 1, 2].map(field), window, cx).into_any_element())
            .into()
    }

    /// Looking at the model, and taking it away.
    fn body_buttons(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.footprint.open.as_deref()?;
        editor.model()?;
        let is_shown = editor.body.is_shown;
        let theme = &self.theme;
        let look = small_button(
            "look at body",
            if is_shown { "Show in 2D" } else { "Show in 3D" },
            theme,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.show_body(!is_shown, cx)));
        let remove = small_button("remove body", "Remove model", theme).on_click(cx.listener(|this, _, _, cx| {
            let done = this.put_model(None, cx);
            this.body_done(done, cx);
        }));
        Some(div().flex().gap(px(6.)).child(look).child(remove).into_any_element())
    }

    /// What can be changed about the solid, cut-out or pins that are selected.
    fn body_part_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.footprint.open.as_deref()?;
        let (body, part) = (editor.body()?.clone(), editor.body_part()?);
        let mut rows = match part {
            Part::Pins(_) => self.pin_rows(body.kind(part)?, body.material(part)?, window, cx),
            _ => self.solid_rows(part, &body, window, cx),
        };
        rows.push(
            self.body_boxes(&[BodyField::Word(Word::Source)], window, cx)
                .into_any_element(),
        );
        let theme = &self.theme;
        let copy = small_button("copy body part", "Copy", theme)
            .on_click(cx.listener(move |this, _, _, cx| this.copy_or_remove(true, part, cx)));
        let remove = small_button("remove body part", "Remove", theme)
            .on_click(cx.listener(move |this, _, _, cx| this.copy_or_remove(false, part, cx)));
        rows.push(div().flex().gap(px(6.)).child(copy).child(remove).into_any_element());
        let name = match part {
            Part::Solid(_) => "Solid",
            Part::Cut(..) => "Cut-out",
            Part::Pins(_) => "Pins",
        };
        Some(self.section(name, "", rows, window, cx))
    }

    fn solid_rows(
        &mut self,
        part: Part,
        body: &ecad_make::body::Body,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(shape) = body.shape(part) else { return vec![] };
        let form = self.choice_box("body-form", "Form", form_name(&shape.form), cx, |this| {
            this.body_form_lines()
        });
        let along = self.choice_box("body-along", "Direction", along_name(shape.along), cx, |this| {
            this.body_along_lines()
        });
        let mut rows = vec![side_by_side([form, along])];
        if let Some(material) = body.material(part) {
            let material = self.choice_box("body-material", "Colour", material_name(material), cx, |this| {
                this.body_material_lines()
            });
            rows.push(side_by_side([material]));
        }
        let mut boxes = vec![[0, 1, 2].map(|n| LENGTH(Length::At(n))).to_vec()];
        match shape.form {
            Form::Outline(_) => {
                boxes.push(vec![BodyField::Word(Word::Points)]);
                boxes.push(vec![LENGTH(Length::Size(shape.along as usize))]);
            }
            _ => boxes.push([0, 1, 2].map(|n| LENGTH(Length::Size(n))).into()),
        }
        let mut edges = vec![LENGTH(Length::Chamfer), LENGTH(Length::Round)];
        if shape.form == Form::Box {
            edges.push(LENGTH(Length::Corners));
        }
        boxes.push(edges);
        // A direction more than there are, for as long as there can be another.
        for row in 0..(body.rows(part).len() + 1).min(DIRECTIONS) {
            let mut copies = vec![BodyField::Word(Word::Copies(row))];
            if row < body.rows(part).len() {
                copies.extend([0, 1].map(|n| LENGTH(Length::Step(row, n))));
            }
            boxes.push(copies);
        }
        rows.extend(
            boxes
                .iter()
                .map(|boxes| self.body_boxes(boxes, window, cx).into_any_element()),
        );
        rows
    }

    fn pin_rows(
        &mut self,
        kind: PinKind,
        material: ecad_make::body::Material,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let kind_box = self.choice_box("body-pins", "Type", kind_name(kind), cx, |this| this.body_kind_lines());
        let material = self.choice_box("body-material", "Colour", material_name(material), cx, |this| {
            this.body_material_lines()
        });
        let size = |n| LENGTH(Length::PinSize(n));
        let boxes = match kind {
            PinKind::Straight => vec![vec![size(0), size(1)], vec![LENGTH(Length::Below), LENGTH(Length::Up)]],
            PinKind::Gull | PinKind::J => vec![
                vec![size(0), size(1)],
                vec![LENGTH(Length::Out), LENGTH(Length::Foot)],
                vec![LENGTH(Length::Span(0)), LENGTH(Length::Span(1))],
            ],
            PinKind::Flat => vec![vec![size(0), size(1), size(2)]],
            PinKind::Without => vec![],
        };
        let mut rows = vec![side_by_side([kind_box, material])];
        rows.push(
            self.body_boxes(&[BodyField::Word(Word::Pads)], window, cx)
                .into_any_element(),
        );
        rows.extend(
            boxes
                .iter()
                .map(|boxes| self.body_boxes(boxes, window, cx).into_any_element()),
        );
        rows
    }

    /// The sizes that the drawing gives for the whole, and what is wrong with the body by them and by the footprint.
    fn whole_body_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let whole = BodyField::Whole;
        let wrong = self
            .footprint
            .open
            .as_deref()
            .and_then(FootprintEditor::wrong_with_body);
        let note = match wrong {
            None => "Checking…",
            Some([]) => "Fits",
            Some(_) => "Doesn't fit",
        };
        let lines = div()
            .text_color(self.theme.warn)
            .children(
                wrong
                    .unwrap_or_default()
                    .iter()
                    .map(|why| div().mb(px(6.)).child(why.clone())),
            )
            .into_any_element();
        let rows = vec![
            lines,
            self.body_boxes(&[0, 1, 2].map(|n| whole(Whole::Total(n))), window, cx)
                .into_any_element(),
            self.body_boxes(&[whole(Whole::Source)], window, cx).into_any_element(),
            self.body_boxes(&[whole(Whole::Differs)], window, cx).into_any_element(),
            self.edge_ticks(cx),
        ];
        self.section("Overall size", note, rows, window, cx)
    }

    /// Where the body goes over the edge of the board, as that of a connector does.
    fn edge_ticks(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(body) = self.footprint.open.as_deref().and_then(FootprintEditor::body) else {
            return div().into_any_element();
        };
        let one = |edge: Edge| {
            let name = ["Left", "Right", "Top", "Bottom"][edge as usize];
            tick(
                ("body over", edge as usize),
                name,
                body.over.contains(&edge),
                &self.theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let part = this.footprint.open.as_deref().and_then(FootprintEditor::body_part);
                this.edit_body(
                    |body| {
                        body.turn_over(edge);
                        part
                    },
                    cx,
                )
            }))
        };
        let row = |edges: [Edge; 2]| div().flex().gap(px(18.)).children(edges.map(one));
        let title = div()
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .child("Over the board's edge");
        let rows = [row([Edge::Left, Edge::Right]), row([Edge::Top, Edge::Bottom])];
        div().child(title).children(rows).into_any_element()
    }
}

fn editor_has_model(workspace: &Workspace) -> bool {
    let editor = workspace.footprint.open.as_deref();
    editor.is_some_and(|editor| editor.model().is_some())
}

fn side_by_side(boxes: impl IntoIterator<Item = Div>) -> AnyElement {
    div().flex().gap(px(6.)).mb(px(6.)).children(boxes).into_any_element()
}
