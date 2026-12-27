//! What is typed about a dimension: its words, and the lengths of its arrows, gaps and letters.

use ecad_dimension::{number, usual_past};
use ecad_edit::Item;
use ecad_model::{Dimension, Nm};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Window, div, prelude::*};

use crate::{
    editing::{amount, boxes::Figure, typed::new_box},
    widgets::{refusal, rows::named},
    workspace::Workspace,
};

/// The keys of the boxes for its words: what it says instead of what is measured, and what stands round that.
pub(crate) const DIMENSION_WORDS: [&str; 3] = ["said", "prefix", "suffix"];

impl Workspace {
    pub(super) fn dimension_word_row(
        &mut self,
        key: &'static str,
        shown: &Dimension,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = &shown.value;
        let (name, words, placeholder) = match key {
            "prefix" => ("Prefix", value.prefix.to_string(), String::new()),
            "suffix" => ("Suffix", value.suffix.to_string(), String::new()),
            // Empty, it goes by what is measured.
            _ => {
                let said = value.said.as_deref().unwrap_or_default().to_owned();
                ("Text", said, number(shown, self.dimension_unit()))
            }
        };
        let about = (self.editing.revision, self.selection.clone());
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.dimension_word_entered(key, name, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(name.into(), entered, window, cx);
        let theme = self.theme.clone();
        let boxes = &mut self.editing.words;
        let body = boxes.show_in_row(&key, (words, (placeholder, ""), about), make, &theme, window, cx);
        let refusal = refusal(boxes.wrong(&key), &theme);
        let body = div()
            .debug_selector(move || format!("box {name}"))
            .child(body)
            .children(refusal);
        named(&theme, name, body).into_any_element()
    }

    fn dimension_word_entered(
        &mut self,
        key: &'static str,
        name: &'static str,
        leaving: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The space between a prefix and the figure is typed with it.
        let Some((words, shown, about)) = self.editing.words.typed_as_is(&key, cx) else {
            return;
        };
        if words == shown || about.0 != self.editing.revision || self.is_held() {
            return self.editing.words.fill(&key, shown, about, window, cx);
        }
        let to: std::sync::Arc<str> = words.as_str().into();
        let change = |dimension: &mut Dimension| {
            let value = &mut dimension.value;
            match key {
                "prefix" => value.prefix = to,
                "suffix" => value.suffix = to,
                _ => value.said = Some(to).filter(|said| !said.is_empty()),
            }
        };
        match self.change_dimension(&about.1.things(), change, cx) {
            Ok(()) => {
                let about = (self.editing.revision, self.selection.clone());
                self.editing.words.fill(&key, words, about, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {name} wasn't changed."), cx);
                self.editing.words.fill(&key, shown, about, window, cx);
            }
            Err(why) => self.editing.words.refuse(&key, why),
        }
        cx.notify();
    }

    /// A length of the one that the panel is about. `None` for figures that are not about dimensions.
    pub(crate) fn dimension_figure(&self, figure: Figure) -> Option<Option<f64>> {
        let of: fn(&Dimension) -> Nm = match figure {
            Figure::ArrowLength => |shown| shown.style.arrow,
            Figure::ArrowGap => |shown| shown.style.gap,
            _ => return None,
        };
        Some(self.dimension_shown().map(|shown| of(&shown) as f64))
    }

    /// Whether a box is about the dimension that these are part of, or the next one.
    pub(crate) fn is_of_dimension(&self, figure: Figure, things: &[Item]) -> bool {
        match figure {
            Figure::ArrowLength | Figure::ArrowGap => true,
            Figure::TextHeight | Figure::TextThickness => self.dimension_of(things).is_some(),
            _ => false,
        }
    }

    /// Makes the change that was typed in such a box, or says why it cannot be.
    pub(crate) fn dimension_figure_typed(
        &mut self,
        figure: Figure,
        words: &str,
        things: &[Item],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let length = amount::length(words, self.unit())?;
        let is_gap = figure == Figure::ArrowGap;
        if length < 0 || length == 0 && !is_gap {
            let least = if is_gap { "0 or more" } else { "greater than 0" };
            return Err(format!("{} must be {least}.", figure.name()));
        }
        let text = self.dimension_of(things).and_then(|dimension| dimension.text.as_ref());
        if figure == Figure::TextThickness && text.is_some_and(|text| length > text.style.size.1 / 2) {
            return Err("The thickness must be at most half the height.".into());
        }
        let change = |dimension: &mut Dimension| {
            let style = &mut dimension.style;
            match (figure, &mut dimension.text) {
                (Figure::ArrowLength, _) => {
                    // The lines go past the crossbar by what suits the arrows, unless the file says otherwise.
                    if style.past == usual_past(style.arrow) {
                        style.past = usual_past(length);
                    }
                    style.arrow = length;
                }
                (Figure::ArrowGap, _) => style.gap = length,
                (Figure::TextHeight, Some(text)) => text.style.size = (length, length),
                (Figure::TextThickness, Some(text)) => text.style.thickness = Some(length),
                _ => {}
            }
        };
        self.change_dimension(things, change, cx)
    }
}
