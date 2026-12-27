//! Taking a standard stackup of a board maker, from the same list as the assistant.

use ecad_edit::{STANDARDS, StackWish, Standard, layers_that_go, restack, what_is_on};
use ecad_model::{Board, Nm};
use gpui::{Context, InteractiveElement, IntoElement};

use crate::{
    editing::relayer::SET_STACKUP,
    overlays::{MenuLine, OverlayContent},
    widgets::{button, opens},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn standards_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = button("standards", "Standard stackups", &self.theme).debug_selector(|| "standards".into());
        opens(button, cx, |this, at, window, cx| {
            let lines = this.lines_of_standards();
            this.open_overlay(OverlayContent::Menu(lines, None), at, window, cx);
        })
    }

    /// Each by its maker and name, under how many layers it has.
    fn lines_of_standards(&self) -> Vec<Option<MenuLine>> {
        let board = &self.design.board;
        let mut lines = vec![];
        let mut count = 0;
        for standard in &STANDARDS {
            if standard.copper_layers() != count {
                count = standard.copper_layers();
                lines.push(Some(MenuLine::head(format!("{count} copper layers"))));
            }
            let wish = wish_for(standard, board);
            let line = match restack(board, standard, &wish, &None) {
                Err(why) => MenuLine::cannot(format!("{}. {why}", standard.name)),
                Ok(plan) => {
                    let is_on = plan.is_of(board);
                    let words = in_words(standard, board, |length| self.unit().full(length as f64, 2));
                    let take = move |this: &mut Self, _: &mut _, cx: &mut Context<Self>| {
                        if !is_on {
                            this.relayer(plan.clone(), SET_STACKUP, cx);
                        }
                    };
                    MenuLine::new(words, take).on(is_on)
                }
            };
            lines.push(Some(line));
        }
        lines
    }
}

/// The stackup as its maker has it. Two layers are sold at any thickness, so that of the board stays.
fn wish_for(standard: &Standard, board: &Board) -> StackWish {
    let copper_layers = standard.copper_layers();
    StackWish {
        copper_layers,
        thickness: match copper_layers == 2 && board.thickness > 0 {
            true => board.thickness,
            false => standard.thickness,
        },
        copper: (None, None),
    }
}

/// Such as "JLCPCB JLC04161H-7628, 1.60 mm, deletes 2 tracks".
fn in_words(standard: &Standard, board: &Board, show: impl Fn(Nm) -> String) -> String {
    let name = match standard.name.contains(standard.maker) {
        true => standard.name.to_owned(),
        false => format!("{} {}", standard.maker, standard.name),
    };
    let on = what_is_on(board, &layers_that_go(board, standard.copper_layers()));
    let deletes = match on.is_empty() {
        true => String::new(),
        false => format!(", deletes {}", on.join(" and ")),
    };
    format!("{name}, {}{deletes}", show(wish_for(standard, board).thickness))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_goes() {
        let board = crate::example::design().board;
        let line = |count: usize| {
            let standard = STANDARDS.iter().find(|one| one.copper_layers() == count).unwrap();
            in_words(standard, &board, |length| format!("{} mm", ecad_model::to_mm(length)))
        };
        assert!(
            line(4).starts_with("JLCPCB JLC04161H-7628, 1.6 mm, deletes "),
            "{}",
            line(4)
        );
        assert_eq!(line(8), "Multi-CB 8L-01, 1.7 mm");
        assert!(line(2).starts_with("OSH Park 2-layer, "), "{}", line(2));
    }
}
