//! The colours of the drawings.

use gpui::Hsla;

use crate::{drawings::card::shown, theme::hex, workspace::Workspace};

/// How many copper layers the drawings can tell apart.
pub(super) const LAYERS: usize = 8;

/// The colours a drawing is made with, and the setting that is pointed at.
#[derive(Clone, Copy)]
pub(crate) struct Inks {
    /// The ground of the board and that of the sheets.
    pub board: Hsla,
    pub sheet: Hsla,
    pub grid: Hsla,
    /// Copper of the first and of the last layer.
    pub front: Hsla,
    pub back: Hsla,
    pub layers: [Hsla; LAYERS],
    pub hole: Hsla,
    pub edge: Hsla,
    pub symbol: Hsla,
    pub body: Hsla,
    pub wire: Hsla,
    /// Nets that bring power, and grounds.
    pub supply: Hsla,
    pub earth: Hsla,
    /// A net with a colour of its own, and a second one.
    pub net: Hsla,
    pub net2: Hsla,
    pub ink: Hsla,
    pub dim: Hsla,
    /// What the setting is about.
    pub lit: Hsla,
    /// The same for words and thin lines, which need more contrast.
    pub told: Hsla,
    pub ok: Hsla,
    pub err: Hsla,
    /// Surfaces of the window.
    pub panel: Hsla,
    pub line: Hsla,
    /// The setting under the pointer. Its dimension is lit.
    pub pointed_at: Option<&'static str>,
}

impl Workspace {
    pub(crate) fn inks(&self) -> Inks {
        let theme = &self.theme;
        let board = self.ground_of_board();
        let sheet = self.sheet_theme();
        // Without a board they are those of one with as many layers as can be told apart.
        let count = self.design.facts.copper.len().max(2);
        let layers = std::array::from_fn(|i| hex(self.settings.looks.layer(i.min(count - 1), count)));
        Inks {
            board,
            sheet: shown(sheet.ground),
            grid: theme.ink3.opacity(0.4),
            front: layers[0],
            back: hex(self.settings.looks.layer(count - 1, count)),
            layers,
            hole: theme.ground,
            edge: theme.ink2,
            symbol: shown(sheet.line),
            body: shown(sheet.body),
            wire: shown(sheet.wire),
            supply: shown(sheet.supply),
            earth: shown(sheet.earth),
            net: hex(0x6f9bff),
            net2: hex(0xe0b52c),
            ink: theme.ink,
            dim: theme.ink2,
            lit: theme.gold,
            told: theme.gold_text,
            ok: theme.ok,
            err: theme.err,
            panel: theme.panel,
            line: theme.line,
            pointed_at: self.pointed_setting,
        }
    }
}

impl Inks {
    /// The ink of the dimension of a setting, which is lit while that is pointed at.
    pub(super) fn ink_of(&self, key: &str) -> Hsla {
        match self.pointed_at == Some(key) {
            true => self.told,
            false => self.dim,
        }
    }
}
