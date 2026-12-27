//! A part's 3D model: its own, or Kestrel's own and why, with the sizes it was built from and how it fits.

use ecad_model::Footprint;
use ecad_render::three::{Failed, Generic, Height, Source};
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
                let why = format!("No matching package, shown as a block. {}", missing(&failed));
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
                judged(inside, if inside { "Inside" } else { "Outside" }.into()),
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
        return "Couldn't show the board's 3D model.".into();
    };
    if first.why.ends_with("wasn't found.") {
        format!("Missing from the board: {}.", short(&first.path))
    } else {
        format!("Couldn't read {}. {}", short(&first.path), first.why)
    }
}

/// Where the sizes came from.
fn source(source: &Source, failed: &[Failed]) -> String {
    match source {
        Source::Name(name) if failed.iter().any(|f| f.path == *name) => "Size from the name.".into(),
        Source::Name(name) => format!("Size from {}.", short(name)),
        Source::Standard(_) => "Standard size for this package.".into(),
        Source::Pads => "Size from the pads.".into(),
        Source::Outline(height) => {
            let height = match height {
                Height::Written => "Height from the footprint's description.".into(),
                Height::Datasheet(series) => format!("Height from the datasheet of {series}."),
                Height::Usual => "Height assumed, usual for this kind of part.".into(),
            };
            format!("Size from the footprint's outline. {height}")
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_told_apart_from_a_bad_one() {
        let library = ecad_render::three::Library::default();
        let path: std::sync::Arc<str> = "${KIPRJMOD}/none.step".into();
        let failed = |why| {
            [Failed {
                path: path.clone(),
                why,
                part: 0,
            }]
        };
        let not_found = library.data(&path).expect_err("there is no such file");
        assert_eq!(
            missing(&failed(not_found)),
            "Missing from the board: ${KIPRJMOD}/none.step."
        );
        assert!(missing(&failed("No solids.".into())).starts_with("Couldn't read"));
    }

    #[test]
    fn an_assumed_height_is_said_to_be_one() {
        let said = |height| source(&Source::Outline(height), &[]);
        assert!(said(Height::Usual).ends_with("Height assumed, usual for this kind of part."));
        assert!(said(Height::Datasheet("Omron G2RL")).ends_with("Height from the datasheet of Omron G2RL."));
    }
}
