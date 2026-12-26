//! A part's 3D model: its own, or Kestrel's own and why, with the sizes it was built from and how it fits.

use ecad_model::Footprint;
use ecad_render::three::{Failed, Generic, Source};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    drawings::board_3d::ModelShown,
    widgets::{
        rows::{Rows, pairs, pairs_two, row},
        tip,
    },
    workspace::Workspace,
};

impl Workspace {
    /// What stands for the part in 3D, once the view has tried to load its model.
    pub(super) fn part_model(
        &mut self,
        part: usize,
        footprint: &Footprint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.board_3d.canvas.read(cx).drawer().model_shown(part)?;
        let (note, body) = match shown {
            ModelShown::Own => {
                let path = footprint.models.iter().find(|m| m.visible).map_or("", |m| &*m.path);
                // The folders before it leave no room for its name.
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
                let file = div()
                    .id("model file")
                    .child(name)
                    .tooltip(tip(&self.theme, path.to_owned(), String::new()));
                (
                    "Own",
                    vec![pairs(&self.theme, vec![("File".into(), file.into_any_element())])],
                )
            }
            ModelShown::Generic(generic, failed) => ("Generic", self.generic_rows(&generic, &failed)),
            ModelShown::Block(failed) => {
                let why = format!(
                    "No family fits this part, so a see-through block stands for it. {}",
                    missing(&failed)
                );
                ("Block", vec![self.why(why)])
            }
        };
        Some(self.section("3D model", note, body, window, cx))
    }

    fn generic_rows(&self, generic: &Generic, failed: &[Failed]) -> Vec<AnyElement> {
        let unit = self.unit();
        let sizes = &generic.sizes;
        let length = |nm: i64| unit.full(nm as f64, 2);
        let family = pairs(&self.theme, vec![row("Family", generic.family.name())]);
        let mut rows: Rows = vec![row("Leads", sizes.leads.to_string())];
        // Between two ends a pitch says nothing.
        let pitch = sizes.pitch.filter(|_| sizes.leads > 2);
        rows.extend(pitch.map(|p| row("Pitch", length(p))));
        rows.extend([
            row("Length", length(sizes.length)),
            row("Width", length(sizes.width)),
            row("Height", length(sizes.height)),
        ]);
        rows.extend(sizes.span.map(|s| row("Span", length(s))));
        let fit = generic.fit;
        let theme = &self.theme;
        let judged = |good: bool, text: String| {
            let colour = if good { theme.ok } else { theme.warn };
            div().text_color(colour).child(text).into_any_element()
        };
        let mut fits: Rows = vec![(
            "On pads".into(),
            judged(fit.on_pads == fit.leads, format!("{} of {}", fit.on_pads, fit.leads)),
        )];
        fits.push(match fit.inside_courtyard {
            Some(inside) => (
                "Courtyard".into(),
                judged(inside, if inside { "Inside" } else { "Reaches out" }.into()),
            ),
            None => row("Courtyard", "The footprint has none"),
        });
        let why = format!("{} {}", missing(failed), source(&generic.source, failed));
        vec![self.why(why), family, pairs_two(theme, rows), pairs(theme, fits)]
    }

    /// A sentence in small grey type, which may break anywhere, as paths do.
    fn why(&self, text: String) -> AnyElement {
        let text = div()
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .mb(px(6.))
            .child(text);
        text.into_any_element()
    }
}

/// Why the board's own model is not shown.
fn missing(failed: &[Failed]) -> String {
    let Some(first) = failed.first() else {
        return "The board's own model could not be shown.".into();
    };
    if first.why.ends_with("was not found.") {
        format!("The board's own is missing: {}.", short(&first.path))
    } else {
        format!(
            "The board's own could not be read: {}. {}",
            short(&first.path),
            first.why
        )
    }
}

/// Where the sizes came from.
fn source(source: &Source, failed: &[Failed]) -> String {
    match source {
        Source::Name(name) if failed.iter().any(|f| f.path == *name) => "Sizes read from that name.".into(),
        Source::Name(name) => format!("Sizes read from {}.", short(name)),
        Source::Standard(_) => "Sizes are the standard ones for the package its name gives.".into(),
        Source::Pads => "Sizes read from the pads.".into(),
    }
}

/// A path with the folders between its first and its file left out.
fn short(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    match parts[..] {
        [first, .., last] if parts.len() > 3 => format!("{first}/…/{last}"),
        _ => path.to_owned(),
    }
}
