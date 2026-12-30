//! The table of via rules: what new vias of each kind get, how deep each may be for its width, whether vias may be
//! in pads, and how many microvias may stand on each other.

use ecad_edit::StackEdit;
use ecad_model::{Board, Cover, ViaInPad, ViaKind, ViaRules, ViaSpan};
use ecad_rules::{IPC_4761, Ipc4761};
use ecad_sim::odd_hole;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use super::{figures::Figure, layers::TITLES, section::ROW, spans::name_of_kind};
use crate::{
    design::project_file,
    editing::amount,
    figures,
    overlays::MenuLine,
    widgets::{TILE, rows::cells, swatch, tiles},
    workspace::Workspace,
};

const COLUMNS: [(&str, f32); 4] = [
    ("Type", 96.),
    ("Protection", 0.),
    ("Worst ratio", -84.),
    ("Max ratio", -84.),
];

const KINDS: [ViaKind; 4] = [ViaKind::Through, ViaKind::Blind, ViaKind::Buried, ViaKind::Micro];

/// The choosers by kind, which need names that last.
const CHOOSERS: [&str; 4] = ["through cover", "blind cover", "buried cover", "micro cover"];

const IN_PAD: [(ViaInPad, &str); 3] = [
    (ViaInPad::Allowed, "Allowed"),
    (ViaInPad::FilledAndCapped, "Filled and capped"),
    (ViaInPad::Refused, "Refused"),
];

impl Workspace {
    pub(super) fn via_rules_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let titles = COLUMNS.map(|(name, wide)| (wide, div().child(name).into_any_element()));
        let rows: Vec<_> = (0..KINDS.len()).map(|i| self.kind_row(i, window, cx)).collect();
        let note = |text: String| {
            div()
                .px(px(9.))
                .pt(px(10.))
                .max_w(px(620.))
                .text_color(theme.ink3)
                .child(text)
        };
        let stacks = self.stack_box(Figure::StackedMicrovias, window, cx).w(px(84.));
        div()
            .id("via rules")
            .role(Role::Grid)
            .aria_label("Via rules")
            .flex_1()
            .min_w_0()
            .child(cells(titles.into()).h(px(TITLES)).px(px(9.)).text_color(theme.ink3))
            .children(rows)
            .child(self.in_pad_choice(cx))
            .child(self.rule_line("Max stacked microvias", stacks.into_any_element()))
            .child(note(self.where_rules_are_kept()))
            .into_any_element()
    }

    /// What the rules mean for the board, and whether that is a warning.
    pub(super) fn say_of_via_rules(&self) -> (String, bool) {
        let board = &self.design.board;
        let deep = board.vias.iter().filter(|via| is_too_deep(board, via)).count();
        match deep {
            0 => (
                "New vias use the settings for their type. Board checks report any that don't comply.".into(),
                false,
            ),
            1 => ("1 via exceeds the aspect ratio. See the board checks.".into(), true),
            many => (
                format!("{many} vias exceed the aspect ratio. See the board checks."),
                true,
            ),
        }
    }

    fn kind_row(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let kind = KINDS[i];
        let board = &self.design.board;
        let deepest = deepest(board, kind).map_or("–".into(), ratio_in_words);
        let is_deep = board.vias.iter().any(|via| via.kind == kind && is_too_deep(board, via));
        let name = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(swatch(self.ink_of_span(kind)))
            .child(name_of_kind(kind));
        let cover = board.via_rules.of(kind).cover;
        let lines = [kind_lines::<0>, kind_lines::<1>, kind_lines::<2>, kind_lines::<3>][i];
        let chooser = self.span_chooser(
            CHOOSERS[i],
            "Protection for new vias",
            cover_name(&cover).into(),
            cx,
            lines,
        );
        let deepest = div().when(is_deep, |s| s.text_color(self.theme.warn)).child(deepest);
        let most = self.stack_box(Figure::AspectRatio(i), window, cx);
        let row = [
            name.into_any_element(),
            div().flex().child(chooser).into_any_element(),
            deepest.into_any_element(),
            most.into_any_element(),
        ];
        cells(COLUMNS.iter().map(|c| c.1).zip(row).collect())
            .id(("via rules", i))
            .role(Role::Row)
            .h(px(ROW))
            .px(px(9.))
            .into_any_element()
    }

    fn in_pad_choice(&self, cx: &mut Context<Self>) -> Div {
        let now = self.design.board.via_rules.in_pad;
        let on = IN_PAD.iter().position(|choice| choice.0 == now);
        let inks = self.inks();
        let list = IN_PAD.map(|(rule, name)| (figures::via_in_pad(&inks, rule).show(TILE), name.into()));
        let choices = tiles("in pad", list.into(), on, &self.theme, cx, |this, i, _, cx| {
            let mut rules = (*this.design.board.via_rules).clone();
            rules.in_pad = IN_PAD[i].0;
            this.change_stack(StackEdit::ViaRules(rules), cx);
        });
        div()
            .px(px(9.))
            .pt(px(9.))
            .pb(px(10.))
            .border_t_1()
            .border_color(self.theme.line)
            .child("Via-in-pad")
            .child(choices.pt(px(6.)))
    }

    fn rule_line(&self, name: &'static str, what: AnyElement) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(ROW + 6.))
            .px(px(9.))
            .border_t_1()
            .border_color(self.theme.line)
            .child(name)
            .child(what)
    }

    fn where_rules_are_kept(&self) -> String {
        let file = self.design.file.as_ref().map(|file| project_file::beside(&file.path));
        let name = file.as_ref().and_then(|file| file.file_name());
        let place = name.map_or(String::new(), |name| {
            format!(" Saved in {} next to the board.", name.to_string_lossy())
        });
        format!("KiCad doesn't support these rules. Via-in-pad means a via in a surface-mount pad.{place}")
    }
}

/// The aspect ratio typed for a kind, or the most microvias typed. Nothing means no limit.
pub(super) fn typed_rules(rules: &ViaRules, figure: Figure, typed: &str) -> Result<Option<ViaRules>, String> {
    let mut rules = rules.clone();
    let number = typed.trim().trim_end_matches(":1").trim();
    match figure {
        Figure::AspectRatio(i) => {
            rules.kinds[i].aspect_ratio = (!number.is_empty()).then(|| amount::plain(number)).transpose()?;
        }
        Figure::StackedMicrovias => {
            let most = (!number.is_empty()).then(|| number.parse::<u8>()).transpose();
            rules.stacked_microvias =
                most.map_err(|_| "Enter a whole number, or leave empty for no limit.".to_owned())?;
        }
        _ => return Ok(None),
    }
    Ok(Some(rules))
}

/// What a box of the via rules shows.
pub(super) fn shown(rules: &ViaRules, figure: Figure) -> String {
    match figure {
        Figure::AspectRatio(i) => rules.kinds[i].aspect_ratio.map_or(String::new(), ratio_in_words),
        Figure::StackedMicrovias => rules.stacked_microvias.map_or(String::new(), |most| most.to_string()),
        _ => String::new(),
    }
}

/// An aspect ratio as fabricators write it.
pub(crate) fn ratio_in_words(ratio: f64) -> String {
    format!("{}:1", (ratio * 100.0).round() / 100.0)
}

/// The choices of what new vias of one kind get.
fn kind_lines<const KIND: usize>(this: &Workspace) -> Vec<Option<MenuLine>> {
    let now = this.design.board.via_rules.kinds[KIND].cover;
    let line = |name: &'static str, cover: Cover| {
        let act = move |this: &mut Workspace, _: &mut _, cx: &mut Context<Workspace>| {
            let mut rules = (*this.design.board.via_rules).clone();
            rules.kinds[KIND].cover = cover;
            this.change_stack(StackEdit::ViaRules(rules), cx);
        };
        Some(MenuLine::new(name, act).on(now == cover))
    };
    let types = IPC_4761.iter().map(|kind| line(kind.name, kind.cover));
    [line("Board default", Cover::default()), None]
        .into_iter()
        .chain(types)
        .collect()
}

fn cover_name(cover: &Cover) -> &'static str {
    match Ipc4761::name_of(cover) {
        "From board setup" => "Board default",
        name => name,
    }
}

/// The highest aspect ratio among the vias of a kind. A hole no drill can make says nothing about the board.
fn deepest(board: &Board, kind: ViaKind) -> Option<f64> {
    let ratios = board.vias.iter().filter(|via| via.kind == kind && !odd_hole(via));
    ratios
        .map(|via| board.depth_of(ViaSpan::of(via)) as f64 / via.drill as f64)
        .max_by(f64::total_cmp)
}

fn is_too_deep(board: &Board, via: &ecad_model::Via) -> bool {
    let most = board.via_rules.of(via.kind).aspect_ratio;
    let ratio = (via.drill > 0).then(|| board.depth_of(ViaSpan::of(via)) as f64 / via.drill as f64);
    matches!((ratio, most), (Some(ratio), Some(most)) if ratio > most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_without_a_real_size_is_not_the_worst_ratio() {
        let copper = |name: &str| ecad_model::Layer {
            name: name.into(),
            title: None,
            kind: ecad_model::LayerKind::Copper(ecad_model::CopperUse::Signal),
            side: ecad_model::Side::Inner,
        };
        let mut board = Board {
            thickness: 1_600_000,
            layers: std::sync::Arc::new(vec![copper("F.Cu"), copper("B.Cu")]),
            ..Default::default()
        };
        let via = |drill| ecad_model::Via {
            size: 600_000,
            drill,
            span: (ecad_model::LayerId(0), ecad_model::LayerId(1)),
            ..Default::default()
        };
        board.vias = std::sync::Arc::new(vec![via(200_000), via(400_000), via(10), via(0)]);
        assert_eq!(deepest(&board, ViaKind::Through), Some(8.0));
        board.vias = std::sync::Arc::new(vec![via(10)]);
        assert_eq!(deepest(&board, ViaKind::Through), None);
    }

    #[test]
    fn rules_are_typed_as_fabricators_write_them_and_nothing_is_no_limit() {
        let rules = ViaRules::default();
        let typed = |figure, words| typed_rules(&rules, figure, words);
        assert_eq!(
            typed(Figure::AspectRatio(3), "0.8:1").unwrap().unwrap().kinds[3].aspect_ratio,
            Some(0.8)
        );
        assert_eq!(
            typed(Figure::AspectRatio(0), "10").unwrap().unwrap().kinds[0].aspect_ratio,
            Some(10.0)
        );
        assert_eq!(
            typed(Figure::AspectRatio(0), "").unwrap().unwrap().kinds[0].aspect_ratio,
            None
        );
        assert_eq!(
            typed(Figure::StackedMicrovias, "2").unwrap().unwrap().stacked_microvias,
            Some(2)
        );
        // What is out of range the edit itself refuses.
        for (figure, wrong) in [(Figure::AspectRatio(0), "deep"), (Figure::StackedMicrovias, "1.5")] {
            assert!(typed(figure, wrong).is_err(), "{wrong}");
        }
        assert_eq!(ratio_in_words(10.666), "10.67:1");
    }
}
