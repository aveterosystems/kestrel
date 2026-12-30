//! Words beside a gap on the board: how large it is, what is asked for and by whom. They stand beside its dimension and
//! move with the board.

use ecad_model::Point;
use ecad_render::gap_side;
use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, Pixels, Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::{
    checks::{Finding, Place},
    theme::Theme,
    widgets::{width_of, write_from},
    workspace::Workspace,
};

const LETTERS: f32 = 13.;
const LINE: f32 = 18.;
/// Round the words, and between them and the edge of the drawing. Its bar is along the top.
const INSET: [f32; 2] = [9., 6.];
const MARGIN: f32 = 10.;
const BAR: f32 = 44.;

/// What to write, and beside what.
struct GapNote {
    /// Both edges of the gap, or the same place twice where there is none to measure.
    ends: [Point; 2],
    lines: Vec<(String, Hsla)>,
    edge: Hsla,
}

impl Workspace {
    /// The note of the finding that is looked at, or of what holds the track on its way.
    pub(super) fn gap_note(&self) -> Option<AnyElement> {
        let note = self
            .note_of_hold()
            .or_else(|| self.note_of_finding())
            .or_else(|| self.note_of_pair())?;
        let (theme, board) = (self.theme.clone(), self.board_canvas.clone());
        let drawn = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let eye = &board.read(cx).drawer().eye;
                if eye.turned().is_some() {
                    return;
                }
                // The board has moved to where it is in this picture by now, as it is drawn first.
                let at = note.ends.map(|end| eye.on_canvas(end));
                let middle = [0, 1].map(|i| ((at[0][i] + at[1][i]) / 2.) as f32);
                let side = gap_side(note.ends, &eye.camera()).map(|v| v as f32);
                note.draw(bounds, middle, side, &theme, window, cx);
            },
        );
        Some(div().absolute().inset_0().child(drawn.size_full()).into_any_element())
    }

    fn note_of_hold(&self) -> Option<GapNote> {
        let ends = self.hold_gap().filter(|_| self.is_hold_beside_gap())?;
        let colours = [self.theme.gold_text, self.theme.ink2];
        Some(GapNote {
            ends,
            lines: self.hold_words().into_iter().zip(colours).collect(),
            edge: self.theme.gold,
        })
    }

    fn note_of_finding(&self) -> Option<GapNote> {
        let (chosen, finding) = self.finding_on_board()?;
        let Place::Board { at, .. } = finding.place else {
            return None;
        };
        let theme = &self.theme;
        let colours = [theme.err, theme.ink].into_iter().chain(std::iter::repeat(theme.ink2));
        Some(GapNote {
            ends: chosen.gap.map_or([at; 2], |gap| [gap.from, gap.to]),
            lines: self.words_beside(finding).into_iter().zip(colours).collect(),
            edge: theme.err,
        })
    }

    /// That of the two objects whose rules are looked at.
    fn note_of_pair(&self) -> Option<GapNote> {
        let (gap, words, is_too_close) = self.pair_note()?;
        let theme = &self.theme;
        let (ink, edge) = match is_too_close {
            true => (theme.err, theme.err),
            false => (theme.gold_text, theme.gold),
        };
        Some(GapNote {
            ends: [gap.from, gap.to],
            lines: words.into_iter().zip([ink, theme.ink2]).collect(),
            edge,
        })
    }

    /// What was found and what is asked for, or what is wrong where neither is a figure, and the rule.
    fn words_beside(&self, finding: &Finding) -> Vec<String> {
        let mut lines = match finding.figures_in_words(self.unit()) {
            Some(figures) => figures.to_vec(),
            None => vec![finding.kind.title().to_owned()],
        };
        lines.extend(finding.rule.as_ref().map(|(rule, _)| rule.clone()));
        lines
    }
}

impl GapNote {
    fn draw(
        &self,
        bounds: Bounds<Pixels>,
        middle: [f32; 2],
        side: [f32; 2],
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        let wide = self.lines.iter().map(|(words, _)| width_of(words, LETTERS, window));
        let wide = wide.fold(0., f32::max) + 2. * INSET[0];
        let high = self.lines.len() as f32 * LINE + 2. * INSET[1];
        let room = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
        let [x, y] = corner(middle, side, [wide, high], room);
        let from = bounds.origin + point(px(x), px(y));
        let area = Bounds::new(from, size(px(wide), px(high)));
        window.paint_quad(fill(area.dilate(px(1.)), self.edge.opacity(0.7)).corner_radii(px(8.)));
        window.paint_quad(fill(area, theme.float).corner_radii(px(7.)));
        for (n, (words, ink)) in self.lines.iter().enumerate() {
            let at = from + point(px(INSET[0]), px(INSET[1] + (n as f32 + 0.5) * LINE));
            write_from(words, at, false, LETTERS, *ink, window, cx);
        }
    }
}

/// Where the note's upper left corner goes: with its near side where `side` leads from the middle of the gap, and all of
/// it on the drawing.
fn corner(middle: [f32; 2], side: [f32; 2], note: [f32; 2], room: [f32; 2]) -> [f32; 2] {
    let long = side[0].hypot(side[1]).max(1.);
    let least = [MARGIN, BAR];
    [0, 1].map(|i| {
        let centre = middle[i] + side[i] + side[i] / long * note[i] / 2.;
        let most = (room[i] - note[i] - MARGIN).max(least[i]);
        (centre - note[i] / 2.).clamp(least[i], most)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_stands_beside_the_gap_and_stays_on_the_drawing() {
        let place = |middle, side| corner(middle, side, [100., 40.], [800., 600.]);
        assert_eq!(place([300., 300.], [42., 0.]), [342., 280.]);
        assert_eq!(place([300., 300.], [0., -42.]), [250., 218.]);
        assert_eq!(place([790., 300.], [42., 0.]), [690., 280.]);
        assert_eq!(place([300., 5.], [0., -42.]), [250., BAR]);
        // A drawing smaller than the note.
        assert_eq!(corner([5., 5.], [42., 0.], [100., 40.], [50., 30.]), [MARGIN, BAR]);
    }
}
