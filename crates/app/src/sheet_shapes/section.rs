//! The width, style, colour and fill of lines and shapes on a sheet, and of the boxes round texts, in the properties.

use ecad_model::{Fill, LineStyle, SchFill};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{
    lengths::Length,
    looks::{Look, Looks, plain},
};
use crate::{
    net_classes::Coloured,
    overlays::{MenuLine, OverlayContent},
    widgets::{
        opens, row_chooser,
        rows::{INSET, named},
    },
    workspace::Workspace,
};

const STYLES: [(LineStyle, &str); 5] = [
    (LineStyle::Solid, "Solid"),
    (LineStyle::Dash, "Dashed"),
    (LineStyle::Dot, "Dotted"),
    (LineStyle::DashDot, "Dash-dot"),
    (LineStyle::DashDotDot, "Dash-dot-dot"),
];

const NO_LINE: &str = "No line";
const OWN_COLOUR: &str = "Own colour";

const FILLS: [(SchFill, &str); 6] = [
    (SchFill::None, "None"),
    (SchFill::Outline, "Line colour"),
    (SchFill::Background, "Symbol body colour"),
    (SchFill::Pattern(Fill::Hatch), "Hatched"),
    (SchFill::Pattern(Fill::ReverseHatch), "Hatched the other way"),
    (SchFill::Pattern(Fill::CrossHatch), "Cross-hatched"),
];

/// What a fill of its own colour begins with.
const FIRST_FILL: [u8; 4] = [217, 165, 20, 255];

impl Workspace {
    /// How the selected drawings look, or how the next one will while the tool is in hand. `None` with neither.
    pub(crate) fn looks_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let looks = self.looks_on_show(false);
        looks.first()?;
        let width = same(&looks, |look| look.width);
        let mut rows = vec![
            self.length_row(Length::LineWidth, width, window, cx),
            self.style_row(&looks, cx),
        ];
        let colour = same(&looks, |look| look.colour);
        rows.extend(self.colour_rows("Colour", Coloured::SheetLine, colour, cx));
        if self.can_fill() {
            let filled = self.looks_on_show(true);
            rows.push(self.fill_row(&filled, cx));
            if let Some(SchFill::Colour(colour)) = same(&filled, |look| look.fill) {
                rows.extend(self.colour_rows("Fill colour", Coloured::SheetFill, Some(Some(colour)), cx));
            }
        }
        let title = if self.can_fill() { "Line and fill" } else { "Line" };
        Some(self.section(title, "", rows, window, cx))
    }

    /// The looks that the section is about, or only those of what can be filled.
    fn looks_on_show(&self, with_inside: bool) -> Vec<Looks> {
        let chosen = self.chosen_shapes();
        if let (true, Some(next)) = (chosen.is_empty(), self.next_looks()) {
            return vec![next];
        }
        let shown = chosen.iter().filter(|one| one.has_inside || !with_inside);
        shown.map(|one| one.looks).collect()
    }

    fn can_fill(&self) -> bool {
        let chosen = self.chosen_shapes();
        match chosen.is_empty() {
            true => self.places_text() || self.settings.outlines.makes_inside(),
            false => chosen.iter().any(|one| one.has_inside),
        }
    }

    /// The colour that a line or a fill was given. `None` as well for those that differ.
    pub(crate) fn look_colour(&self, of_fill: bool) -> Option<u32> {
        let looks = self.looks_on_show(of_fill);
        let colour = match of_fill {
            false => same(&looks, |look| look.colour)?,
            true => match same(&looks, |look| look.fill)? {
                SchFill::Colour(colour) => Some(colour),
                _ => None,
            },
        };
        colour.map(plain)
    }

    fn style_row(&self, looks: &[Looks], cx: &mut Context<Self>) -> AnyElement {
        let now = same(looks, |look| (look.width >= 0).then_some(look.style));
        let word = match now {
            None => "Mixed",
            Some(None) => NO_LINE,
            Some(Some(style)) => STYLES
                .iter()
                .find(|(one, _)| *one == style)
                .map_or("", |(_, name)| name),
        };
        let can_go = looks.iter().any(|look| look.fill != SchFill::None);
        let button = row_chooser("linestyle", "Line style", word, &self.theme).debug_selector(|| "Line style".into());
        let button = opens(button, cx, move |this, at, window, cx| {
            let line = |(style, name): (LineStyle, &'static str)| {
                let line = MenuLine::new(name, move |this: &mut Self, _, cx| {
                    this.give_look(Look::Style(style), false, cx)
                });
                Some(line.on(now == Some(Some(style))))
            };
            let mut list: Vec<_> = STYLES.into_iter().map(line).collect();
            if can_go {
                let none = MenuLine::new(NO_LINE, |this: &mut Self, _, cx| {
                    this.give_look(Look::NoLine, false, cx)
                });
                list.extend([None, Some(none.on(now == Some(None)))]);
            }
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        named(&self.theme, "Style", div().child(button)).into_any_element()
    }

    /// The button with a colour, and what there is to choose from while that is open. `None` for those that differ.
    fn colour_rows(
        &self,
        name: &'static str,
        what: Coloured,
        colour: Option<Option<[u8; 4]>>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (shown, word) = match colour {
            None => (None, "Mixed".to_owned()),
            Some(None) => (None, "Default".to_owned()),
            Some(Some(colour)) => (Some(plain(colour)), format!("#{:06x}", plain(colour))),
        };
        let button = self
            .colour_opener(name, name, what.clone(), shown, cx)
            .debug_selector(move || name.into());
        let body = div().flex().items_center().gap(px(8.)).pl(px(INSET)).child(button);
        let row = named(&self.theme, name, body.child(word)).into_any_element();
        let choices = self.colour_choices(&what, cx);
        let choices = choices.map(|choices| choices.my(px(4.)).into_any_element());
        std::iter::once(row).chain(choices).collect()
    }

    fn fill_row(&self, looks: &[Looks], cx: &mut Context<Self>) -> AnyElement {
        let now = same(looks, |look| look.fill);
        let has_own = matches!(now, Some(SchFill::Colour(_)));
        let word = match now {
            None => "Mixed",
            Some(SchFill::Colour(_)) => OWN_COLOUR,
            Some(fill) => FILLS
                .iter()
                .find(|(one, _)| *one == fill)
                .map_or("Solid", |(_, name)| name),
        };
        let button = row_chooser("shapefill", "Fill", word, &self.theme).debug_selector(|| "Fill".into());
        let button = opens(button, cx, move |this, at, window, cx| {
            let line = |(fill, name): (SchFill, &'static str)| {
                let line = MenuLine::new(name, move |this: &mut Self, _, cx| {
                    this.give_look(Look::Fill(fill), false, cx)
                });
                Some(line.on(now == Some(fill)))
            };
            let mut list: Vec<_> = FILLS.into_iter().map(line).collect();
            let own = MenuLine::new(OWN_COLOUR, move |this: &mut Self, _, cx| {
                if !has_own {
                    this.give_look(Look::Fill(SchFill::Colour(FIRST_FILL)), false, cx);
                }
                this.colouring = Some(Coloured::SheetFill);
            });
            list.insert(3, Some(own.on(has_own)));
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        named(&self.theme, "Fill", div().child(button)).into_any_element()
    }
}

/// What all of them have. `None` if they differ.
pub(super) fn same<L, T: PartialEq>(list: &[L], of: impl Fn(&L) -> T) -> Option<T> {
    let first = of(list.first()?);
    list.iter().all(|one| of(one) == first).then_some(first)
}
