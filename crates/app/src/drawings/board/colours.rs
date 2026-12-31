//! The colours that drawings of a board have: ready-made ones, those the user changed, and marks and letters that can be
//! read on them.

use ecad_model::{Board, LayerId, LayerKind};
use ecad_render::{Theme, contrast, rgb};
use gpui::Hsla;

use crate::{
    drawings::card::{colour, shown},
    theme::{BoardColour, Looks, Mode, to_hex},
    workspace::Workspace,
};

/// What letters need to be read, as WCAG 2 has it.
const READABLE: f32 = 4.5;

impl Workspace {
    pub(crate) fn board_theme(&self) -> Theme {
        self.theme_of_board(&self.design.board, &self.design.facts.copper)
    }

    /// The colours of any board, on a surface of the window. `copper` are its copper layers from the top.
    pub(crate) fn theme_of_board(&self, board: &Board, copper: &[LayerId]) -> Theme {
        self.with_marks(self.coloured(board, copper), board)
    }

    /// The same for a drawing without a board, such as that of a footprint.
    pub(crate) fn theme_without_board(&self, board: &Board, copper: &[LayerId]) -> Theme {
        let mut theme = self.coloured(board, copper);
        theme.board = theme.ground;
        self.with_marks(theme, board)
    }

    /// The same for the drawing people work on, which has a ground of its own that copper stands out from.
    pub(super) fn flat_theme(&self, board: &Board, copper: &[LayerId]) -> Theme {
        let Theme { ground, grid, .. } = self.stock_theme(board);
        let mut theme = Theme {
            ground,
            grid,
            ..self.theme_of_board(board, copper)
        };
        let own = BoardColour::Background;
        if let Some(&colour) = self.settings.looks.own_board().get(&own) {
            own.give(&mut theme, board, colour);
            theme.grid = grid_on(colour);
        }
        theme
    }

    #[cfg(test)]
    pub(crate) fn flat_theme_now(&self) -> Theme {
        self.flat_theme(&self.design.board, &self.design.facts.copper)
    }

    /// What the board lies on in the drawing.
    pub(crate) fn ground_of_board(&self) -> Hsla {
        shown(self.stock_theme(&self.design.board).ground)
    }

    fn stock_theme(&self, board: &Board) -> Theme {
        Theme::ready(self.settings.looks.ready(), self.theme.dark, board)
    }

    fn coloured(&self, board: &Board, copper: &[LayerId]) -> Theme {
        let looks = &self.settings.looks;
        let mut to = self.stock_theme(board);
        to.ground = colour(self.theme.ground);
        to.grid = colour(self.theme.frame);
        for (i, l) in copper.iter().enumerate() {
            if let Some(own) = to.layers.get_mut(l.0 as usize) {
                *own = rgb(looks.layer(i, copper.len()));
            }
        }
        for (what, colour) in looks.own_board() {
            if *what != BoardColour::Background {
                what.give(&mut to, board, *colour);
            }
        }
        to
    }

    /// Gives marks and names the colours of the window. On a dark board in a light window they are those of a dark
    /// one, and the other way round.
    fn with_marks(&self, mut to: Theme, board: &Board) -> Theme {
        let reads = |theme: &crate::theme::Theme| contrast(colour(theme.ink), to.board);
        let mut window = self.theme.clone();
        if reads(&window) < READABLE {
            let mode = if window.dark { Mode::Light } else { Mode::Dark };
            let looks = &self.settings.looks;
            let other = crate::theme::Theme::new(&Looks { mode, ..looks.clone() });
            if reads(&other) > reads(&window) {
                let usual = Theme::ready(Default::default(), other.dark, &Board::default());
                (to.hole, to.glow, to.tone) = (usual.hole, usual.glow, usual.tone);
                // The line round the board is no exception, unless it has a colour of the user's own.
                if !looks.own_board().contains_key(&BoardColour::Edge) {
                    BoardColour::Edge.give(&mut to, board, to_hex(other.ink));
                }
                window = other;
            }
        }
        to.ink = colour(window.ink);
        to.faint = colour(window.ink3);
        to.gold = colour(window.gold);
        to.error = colour(window.err);
        to.warning = colour(window.warn);
        to.added = colour(window.ok);
        to.action = colour(window.act);
        to
    }

    /// The colour of something on the board as the drawing has it now, but for how see-through it is.
    pub(crate) fn board_colour(&self, what: BoardColour) -> Option<u32> {
        let design = &self.design;
        let theme = self.flat_theme(&design.board, &design.facts.copper);
        let active = design.facts.copper.get(self.board_shows.layer).copied();
        let colour = what.of(&theme, &design.board, active.unwrap_or(LayerId(0)))?;
        Some(to_hex(shown(colour).opacity(1.)))
    }

    /// The colour that drawings of the board have for a kind of layer.
    pub(crate) fn colour_of_kind(&self, kind: LayerKind) -> Hsla {
        let mut layers = self.design.board.layers.iter().zip(self.board_theme().layers);
        let own = layers.find(|(l, _)| l.kind == kind);
        own.map_or(self.theme.ink3, |(_, c)| shown(c).opacity(1.))
    }

    /// The colour of pads that go through the board.
    pub(crate) fn ring_colour(&self) -> Hsla {
        shown(self.board_theme().ring)
    }
}

/// A grid that is just seen on a ground.
fn grid_on(ground: u32) -> ecad_render::Colour {
    let ground = rgb(ground);
    let [black, white] = [0x000000, 0xffffff].map(rgb);
    let to = if contrast(ground, black) > contrast(ground, white) {
        black
    } else {
        white
    };
    std::array::from_fn(|i| ground[i] + (to[i] - ground[i]) * 0.15)
}
