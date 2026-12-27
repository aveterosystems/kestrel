//! The boxes in the properties panel where the sizes and sources of the body are typed, and where a model's file is
//! moved, turned and scaled. Enter, or leaving the box, makes the change, which is one step.

use std::hash::{DefaultHasher, Hash, Hasher};

use ecad_make::body::{Length, Part, PinKind, Whole, Word};
use ecad_model::{Model3d, mm, to_mm};
use gpui::{Context, Div, Window, div};

use crate::{
    editing::{amount, typed::new_box},
    footprint_editor::FootprintEditor,
    library_editor::labelled_boxes,
    settings::Unit,
    workspace::Workspace,
};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum BodyField {
    /// Of the part that is selected.
    Length(Length),
    Word(Word),
    Whole(Whole),
    /// Of the model, by its axis.
    Offset(usize),
    Turn(usize),
    Scale(usize),
}

impl BodyField {
    /// What stands over the box. The sizes of pins are called by what their kind has.
    fn name(self, kind: Option<PinKind>) -> &'static str {
        let axis = |names: [&'static str; 3], n: usize| names[n.min(2)];
        match self {
            Self::Length(Length::At(n)) => axis(["X", "Y", "Above board"], n),
            Self::Length(Length::Size(n)) => axis(["Size X", "Size Y", "Height"], n),
            Self::Length(Length::Chamfer) => "Chamfer",
            Self::Length(Length::Round) => "Rounding",
            Self::Length(Length::Corners) => "Corner radius",
            Self::Length(Length::Step(_, n)) => axis(["Pitch X", "Pitch Y", "Pitch up"], n),
            Self::Length(Length::PinSize(n)) => match kind {
                Some(PinKind::Straight) => axis(["Size X", "Size Y", ""], n),
                Some(PinKind::Flat) => axis(["Width", "Length", "Thickness"], n),
                _ => axis(["Width", "Thickness", ""], n),
            },
            Self::Length(Length::Below) => "Below board",
            Self::Length(Length::Up) => "Into the body",
            Self::Length(Length::Out) => "Leaves at",
            Self::Length(Length::Foot) => "Foot",
            Self::Length(Length::Span(n)) => axis(["Tip to tip X", "Tip to tip Y", ""], n),
            Self::Word(Word::Points) => "Corners, mm",
            Self::Word(Word::Copies(0)) => "Copies",
            Self::Word(Word::Copies(_)) => "Rows of copies",
            Self::Word(Word::Pads) => "Pads",
            Self::Word(Word::Source) | Self::Whole(Whole::Source) => "Source",
            Self::Whole(Whole::Total(n)) => axis(["Size X, mm", "Size Y, mm", "Height, mm"], n),
            Self::Whole(Whole::Differs) => "Why it isn't as the footprint draws it",
            Self::Offset(n) => axis(["Offset X", "Offset Y", "Offset Z"], n),
            Self::Turn(n) => axis(["Turn X", "Turn Y", "Turn Z"], n),
            Self::Scale(n) => axis(["Scale X", "Scale Y", "Scale Z"], n),
        }
    }

    /// What it says while it is empty.
    fn empty(self) -> &'static str {
        match self {
            Self::Word(Word::Pads) => "All others",
            Self::Length(Length::PinSize(1)) => "Round",
            Self::Whole(Whole::Total(_)) => "None",
            Self::Whole(Whole::Source) => "Datasheet, page 3",
            _ => "",
        }
    }
}

impl FootprintEditor {
    /// What a box shows.
    fn shown_of_body(&self, field: BodyField, unit: Unit) -> String {
        let of_part = |show: &dyn Fn(&ecad_make::body::Body, Part) -> Option<String>| {
            let (body, part) = (self.body()?, self.body_part()?);
            show(body, part)
        };
        let of_model = |show: &dyn Fn(&Model3d) -> f64| {
            let shown = self.model().map(|model| (show(model) * 1e4).round() / 1e4);
            shown.map_or(String::new(), |shown| shown.to_string())
        };
        match field {
            BodyField::Length(length) => of_part(&|body, part| {
                let length = body.length(part, length)?;
                Some(unit.show(length as f64, 3))
            })
            .unwrap_or_default(),
            BodyField::Word(word) => of_part(&|body, part| body.word(part, word)).unwrap_or_default(),
            BodyField::Whole(word) => self.body().map_or(String::new(), |body| body.whole(word)),
            BodyField::Offset(n) => {
                let offset = self.model().map(|model| unit.show(mm(model.offset[n]) as f64, 3));
                offset.unwrap_or_default()
            }
            BodyField::Turn(n) => of_model(&|model| model.rotate[n]),
            BodyField::Scale(n) => of_model(&|model| model.scale[n]),
        }
    }

    /// What the boxes are about: this version of the footprint, with this part of its body.
    fn body_stamp(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.history.version(), self.body.at, self.body_part()).hash(&mut hasher);
        hasher.finish()
    }
}

impl Workspace {
    /// Boxes side by side, each under its name, with what is wrong with what was typed under them.
    pub(super) fn body_boxes(&mut self, fields: &[BodyField], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let boxes: Vec<Div> = fields.iter().map(|&field| self.body_box(field, window, cx)).collect();
        let editor = self.footprint.open.as_deref();
        let wrong = editor.and_then(|e| fields.iter().find_map(|field| e.body.boxes.wrong(field)));
        let wrong = wrong.map(str::to_owned);
        let kind = editor.and_then(|e| e.body()?.kind(e.body_part()?));
        let named = fields.iter().map(|field| field.name(kind)).zip(boxes).collect();
        labelled_boxes(named, wrong, &self.theme)
    }

    fn body_box(&mut self, field: BodyField, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (unit, theme) = (self.unit(), self.theme.clone());
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return div();
        };
        let (shown, about) = (editor.shown_of_body(field, unit), editor.body_stamp());
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.body_field_entered(field, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(field.name(None).into(), entered, window, cx);
        let boxes = &mut editor.body.boxes;
        boxes.show(&field, (shown, field.empty(), about), make, &theme, window, cx)
    }

    /// Makes the change that was typed, or says why it can't be made.
    fn body_field_entered(&mut self, field: BodyField, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let Some((words, shown, stamp)) = editor.body.boxes.typed(&field, cx) else {
            return;
        };
        // What it was about holds only as long as neither the footprint nor what is selected has changed.
        let done = match words == shown || stamp != editor.body_stamp() {
            true => Ok(()),
            false => self.set_on_body(field, &words, unit, cx),
        };
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        match done {
            Err(why) if !leaving => editor.body.boxes.refuse(&field, why),
            done => {
                let (shown, stamp) = (editor.shown_of_body(field, unit), editor.body_stamp());
                editor.body.boxes.fill(&field, shown, stamp, window, cx);
                if let Err(why) = done {
                    self.flash(format!("{why} Nothing was changed."), cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn set_on_body(
        &mut self,
        field: BodyField,
        typed: &str,
        unit: Unit,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let editor = self.footprint.open.as_deref().ok_or("No footprint is open.")?;
        let part = editor.body_part();
        match field {
            BodyField::Length(_) | BodyField::Word(_) => {
                let part = part.ok_or("Select a part of the body first.")?;
                let length = |typed| match typed {
                    "" => Ok(0),
                    typed => amount::length(typed, unit),
                };
                self.change_solids(
                    |body| {
                        match field {
                            BodyField::Length(at) => body.set_length(part, at, length(typed)?)?,
                            BodyField::Word(word) => body.set_word(part, word, typed)?,
                            _ => {}
                        }
                        Ok(Some(part))
                    },
                    cx,
                )
            }
            BodyField::Whole(word) => self.change_solids(
                |body| {
                    body.set_whole(word, typed)?;
                    Ok(part)
                },
                cx,
            ),
            BodyField::Offset(n) => {
                let to = to_mm(amount::length(typed, unit)?);
                self.change_model(|model| model.offset[n] = to, cx)
            }
            BodyField::Turn(n) => {
                let to = amount::angle(typed)?;
                self.change_model(|model| model.rotate[n] = to, cx)
            }
            BodyField::Scale(n) => {
                let to = amount::plain(typed)?;
                if !(to.is_finite() && to > 0.) {
                    return Err("Must be greater than 0.".into());
                }
                self.change_model(|model| model.scale[n] = to, cx)
            }
        }
    }

    fn change_model(&mut self, change: impl FnOnce(&mut Model3d), cx: &mut Context<Self>) -> Result<(), String> {
        let editor = self.footprint.open.as_deref();
        let mut model = editor
            .and_then(FootprintEditor::model)
            .ok_or("The model isn't there any more.")?
            .clone();
        change(&mut model);
        self.put_model(Some(model), cx)
    }
}
