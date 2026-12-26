//! Where the selection goes once what is being typed for its place is entered, said beneath the boxes.

use ecad_model::Nm;
use gpui::{
    AnyElement, App, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Styled, StyledText, div, px,
};

use super::{amount, boxes::Figure};
use crate::{settings::Unit, workspace::Workspace};

/// What stands beneath the boxes: words, a figure that matters, and words after it.
type Line = (&'static str, String, String);

impl Workspace {
    /// `None` while nothing is being typed for a place. `figures` are the boxes on show.
    pub(super) fn moving_to(&self, figures: &[Figure], cx: &App) -> Option<AnyElement> {
        // A group moves as one, and has no place that could be typed.
        if self.is_group() {
            return None;
        }
        let unit = self.unit();
        let mut places = figures.iter().filter(|f| matches!(f, Figure::X | Figure::Y));
        let (before, figure, after) = places.find_map(|&figure| {
            let own = self.figure_of_selection(figure)?;
            let words = self.editing.boxes.words(&figure, cx)?;
            // The box may be rounded, so it counts only once it says something else.
            let shown = own.map_or(String::new(), |own| figure.show(own, unit));
            let is_left_right = figure == Figure::X;
            let ways = match (is_left_right, self.board_shows.flipped) {
                (true, false) => ["to the left", "to the right"],
                (true, true) => ["to the right", "to the left"],
                (false, _) => ["up", "down"],
            };
            (words != shown).then(|| line(&words, own.map(|own| own as Nm), ways, unit))
        })?;
        let theme = &self.theme;
        let ink = HighlightStyle::color(theme.ink);
        let place = before.len()..before.len() + figure.len();
        // As one text, so that it breaks between words where the panel is narrow.
        let words = StyledText::new(format!("{before}{figure}{after}")).with_highlights([(place, ink)]);
        let line = div()
            .debug_selector(|| "moving to".into())
            .mt(px(6.))
            .text_size(px(12.))
            .text_color(theme.ink3)
            .child(words);
        Some(line.into_any_element())
    }
}

/// `own` is where it is now, or `None` of several things in different places. `ways` are towards smaller figures and
/// towards larger ones.
fn line(words: &str, own: Option<Nm>, ways: [&str; 2], unit: Unit) -> Line {
    let full = |nm: Nm| unit.full(nm as f64, 3).replace(' ', "\u{a0}");
    let Ok(to) = amount::length(words, unit) else {
        return (
            "Type a length, or a sum such as 42.5 + 1.27",
            String::new(),
            String::new(),
        );
    };
    let Some(own) = own else {
        return ("All go to\u{a0}", full(to), String::new());
    };
    let by = to - own;
    // Less than the figures can show is no move that anyone asked for.
    if unit.show(by as f64, 3) == unit.show(0., 3) {
        return ("Where it is now", String::new(), String::new());
    }
    let far = unit.show(by.abs() as f64, 3);
    (
        "Moves to\u{a0}",
        full(to),
        format!(", {far} {}", ways[usize::from(by > 0)]),
    )
}

#[cfg(test)]
mod tests {
    use ecad_model::mm;

    use super::*;

    const ACROSS: [&str; 2] = ["to the left", "to the right"];

    fn said(words: &str, own: Option<f64>, unit: Unit) -> String {
        let (before, figure, after) = line(words, own.map(mm), ACROSS, unit);
        format!("{before}{figure}{after}").replace('\u{a0}', " ")
    }

    #[test]
    fn a_sum_says_where_it_leads_and_how_far() {
        let from = |words| said(words, Some(42.5), Unit::Mm);
        assert_eq!(from("42.5 + 1.27"), "Moves to 43.770 mm, 1.270 to the right");
        assert_eq!(from("40"), "Moves to 40.000 mm, 2.500 to the left");
        assert_eq!(from("40 + 2.5"), "Where it is now");
        assert_eq!(from("42.5 +"), "Type a length, or a sum such as 42.5 + 1.27");
        let in_mil = said("1100", Some(25.4), Unit::Mil);
        assert_eq!(in_mil, "Moves to 1100.0 mil, 100.0 to the right");
    }

    #[test]
    fn things_in_different_places_all_go_to_one() {
        assert_eq!(said("10", None, Unit::Mm), "All go to 10.000 mm");
    }
}
