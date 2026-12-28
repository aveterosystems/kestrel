//! The lists that the body is made from: what to begin with, what to add, and the form, material and pins of a part.

use std::sync::Arc;

use ecad_make::body::{Axis, Body, Form, Material, Part, PinKind};
use ecad_render::three::pads::outline;
use gpui::{Context, SharedString};

use crate::{footprint_editor::FootprintEditor, overlays::MenuLine, workspace::Workspace};

pub(super) const FORMS: [(Form, &str); 3] = [
    (Form::Box, "Box"),
    (Form::Cylinder, "Cylinder"),
    (Form::Outline(vec![]), "Outline"),
];

pub(super) fn form_name(form: &Form) -> &'static str {
    match form {
        Form::Box => "Box",
        Form::Cylinder => "Cylinder",
        Form::Outline(_) => "Outline",
    }
}

pub(super) fn along_name(axis: Axis) -> &'static str {
    ["Along X", "Along Y", "Upright"][axis as usize]
}

pub(super) fn kind_name(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Straight => "Through hole",
        PinKind::Gull => "Gull wing",
        PinKind::J => "J lead",
        PinKind::Flat => "Flat",
        PinKind::Without => "None",
    }
}

pub(super) fn material_name(material: Material) -> SharedString {
    let name = material.name();
    format!("{}{}", name[..1].to_uppercase(), &name[1..]).into()
}

/// A line that changes the body, and selects what that gives.
fn line(name: impl Into<SharedString>, change: impl Fn(&mut Body) -> Option<Part> + 'static) -> MenuLine {
    MenuLine::new(name, move |this: &mut Workspace, _, cx| this.edit_body(&change, cx))
}

impl Workspace {
    fn body_now(&self) -> Option<(&Arc<Body>, Option<Part>)> {
        let editor = self.footprint.open.as_deref()?;
        Some((editor.body()?, editor.body_part()))
    }

    /// What a model can begin with, in place of the one that is there.
    pub(super) fn body_start_lines(&self) -> Vec<MenuLine> {
        let editor = self.footprint.open.as_deref();
        let generic = editor.and_then(FootprintEditor::generic_body);
        let generic = generic.map(|body| {
            MenuLine::new("Generic model of the package", move |this: &mut Workspace, _, cx| {
                this.start_body(body.clone(), cx);
            })
        });
        let empty = MenuLine::new("Empty body", |this: &mut Workspace, _, cx| {
            this.start_body(Body::default(), cx);
        });
        let file = MenuLine::new("STEP or WRL file…", |this: &mut Workspace, window, cx| {
            this.ask_for_library_file("Use model", Self::use_model_file, window, cx);
        });
        generic.into_iter().chain([empty, file]).collect()
    }

    pub(super) fn body_add_lines(&self) -> Vec<MenuLine> {
        let editor = self.footprint.open.as_deref();
        let drawn = editor.and_then(|e| outline(e.history.footprint(), e.history.layers(), false));
        let drawn = Arc::new(drawn);
        let mut lines: Vec<MenuLine> = FORMS
            .into_iter()
            .map(|(form, name)| {
                let drawn = drawn.clone();
                line(name, move |body| {
                    Some(body.add_solid(form.clone(), Option::as_ref(&drawn)))
                })
            })
            .collect();
        let part = self.body_now().and_then(|(_, part)| part);
        if let Some(Part::Solid(n) | Part::Cut(n, _)) = part {
            lines.push(line("Cut-out in the solid", move |body| body.add_cut(n)));
        }
        lines.push(line("Pins", |body| Some(body.add_pins())));
        lines
    }

    pub(super) fn body_form_lines(&self) -> Vec<MenuLine> {
        let Some((body, Some(part))) = self.body_now() else {
            return vec![];
        };
        let now = body.shape(part).map(|shape| form_name(&shape.form));
        let line = |(form, name): (Form, &'static str)| {
            let is_now = now == Some(name);
            line(name, move |body| {
                // Corners that were typed aren't lost by choosing what it is already.
                if !is_now {
                    body.set_form(part, form.clone());
                }
                Some(part)
            })
            .on(is_now)
        };
        FORMS.into_iter().map(line).collect()
    }

    pub(super) fn body_along_lines(&self) -> Vec<MenuLine> {
        let Some((body, Some(part))) = self.body_now() else {
            return vec![];
        };
        let now = body.shape(part).map(|shape| shape.along);
        let line = |axis| {
            line(along_name(axis), move |body| {
                body.set_along(part, axis);
                Some(part)
            })
            .on(now == Some(axis))
        };
        Axis::ALL.into_iter().rev().map(line).collect()
    }

    pub(super) fn body_material_lines(&self) -> Vec<MenuLine> {
        let Some((body, Some(part))) = self.body_now() else {
            return vec![];
        };
        let now = body.material(part);
        let line = |material| {
            line(material_name(material), move |body| {
                body.set_material(part, material);
                Some(part)
            })
            .on(now == Some(material))
        };
        let is_pin = matches!(part, Part::Pins(_));
        let fits = |material: &Material| !is_pin || material.is_metal();
        Material::ALL.into_iter().filter(fits).map(line).collect()
    }

    pub(super) fn body_kind_lines(&self) -> Vec<MenuLine> {
        let Some((body, Some(part))) = self.body_now() else {
            return vec![];
        };
        let now = body.kind(part);
        let line = |kind| {
            line(kind_name(kind), move |body| {
                if now != Some(kind) {
                    body.set_kind(part, kind);
                }
                Some(part)
            })
            .on(now == Some(kind))
        };
        PinKind::ALL.into_iter().map(line).collect()
    }

    /// Selects a part of the body, or none if it is selected already.
    pub(super) fn select_body_part(&mut self, part: Part, cx: &mut Context<Self>) {
        if let Some(editor) = self.footprint.open.as_deref_mut() {
            editor.body.part = (editor.body.part != Some(part)).then_some(part);
        }
        cx.notify();
    }
}
