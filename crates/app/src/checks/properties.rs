//! The finding that is looked at, in the properties panel.

use ecad_check::drc;
use ecad_model::Severity;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::finding::{Finding, Kind, Place};
use crate::{
    board_setup::SetupPage,
    widgets::rows::{pairs, row},
    widgets::{link, marked, swatch},
    workspace::Workspace,
};

impl Workspace {
    /// `None` when no finding is looked at.
    pub(crate) fn finding_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let (place, count) = self.place_in_kind()?;
        let (chosen, finding) = self.chosen_finding()?;
        let (set, at, finding) = (chosen.set, chosen.at, finding.clone());
        let severity = match finding.severity {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Excluded | Severity::Ignore => "Accepted",
        };
        let steps = self.head_commands(&[("prevfound", "Previous finding"), ("nextfound", "Next finding")], cx);
        let about = format!("{severity}, {place} of {count}");
        let mut out = vec![self.heading(finding.kind.title(), about, steps)];
        if self.is_out_of_date(set) {
            let note = "The board has changed since. This may be out of date.";
            let note = div().px(px(14.)).pb(px(8.)).text_color(self.theme.warn).child(note);
            out.push(note.into_any_element());
        }
        let mut facts = self.finding_facts(&finding, cx);
        facts.extend(self.acceptance(set, at, &finding, window, cx));
        out.push(self.section("Finding", "", facts, window, cx));
        if !finding.between.is_empty() {
            let line = |words: &String| div().py(px(2.)).child(marked(words.clone())).into_any_element();
            let lines = finding.between.iter().take(MOST).map(line).collect();
            let more = finding.between.len().saturating_sub(MOST);
            let note = if more > 0 {
                format!("{more} more")
            } else {
                String::new()
            };
            out.push(self.section("Between", note, lines, window, cx));
        }
        Some(out)
    }

    fn finding_facts(&self, finding: &Finding, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let [actual, needs] = finding.figures(self.unit());
        let mut rows = vec![];
        if finding.found.is_some() {
            let figure = div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.err)
                .child(actual);
            rows.push(("Actual".into(), figure.into_any_element()));
        }
        if finding.wanted.is_some() {
            rows.push(row("Needs", needs));
        }
        if let Some((rule, page)) = &finding.rule {
            let (page, words) = (*page, rule.clone());
            let is_via_rule = matches!(
                finding.kind,
                Kind::Board(drc::Kind::ViaInPad | drc::Kind::StackedMicrovias | drc::Kind::AspectRatio)
            );
            let open = move |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                match page {
                    None => return this.show_rule(&words, cx),
                    Some(SetupPage::Stack) if is_via_rule => this.stack_page.show_via_rules(),
                    Some(SetupPage::Stack) => this.stack_page.show_spans(),
                    _ => {}
                }
                this.open_setup(page, window, cx);
            };
            let link = link("setby", rule.clone(), theme)
                .debug_selector(|| "set by".into())
                .whitespace_normal()
                .on_click(cx.listener(open));
            rows.push(("Set by".into(), div().flex().child(link).into_any_element()));
        }
        match finding.place {
            Place::Board { layer: Some(layer), .. } => {
                let name = self.design.layer_name(layer).to_owned();
                let place = div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(swatch(self.colour_of(layer)));
                rows.push(("Where".into(), place.child(name).into_any_element()));
            }
            Place::Board { layer: None, .. } => {}
            Place::Sheet { sheet, .. } => rows.push(row("Sheet", self.design.sheet_name(sheet).to_owned())),
        }
        let mut out = vec![];
        if finding.own_text().is_some() {
            out.push(
                div()
                    .mb(px(6.))
                    .child(ecad_text::plain(&finding.text))
                    .into_any_element(),
            );
        }
        out.push(pairs(theme, rows));
        out
    }
}

/// How many of the things it is about are listed.
const MOST: usize = 40;
