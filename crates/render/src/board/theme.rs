//! The colours of a board.

use ecad_model::*;

use crate::{
    colour::{Colour, contrast, faded, rgb},
    flat::palette::Palette,
};

/// Colours of copper layers: the top one, those inside, and the bottom one. The first six inside are strong and the next
/// six pale, so that boards of up to 14 layers have no colour twice.
pub const DARK_COPPER: [u32; 14] = [
    0xea3427, 0xbd8a17, 0x2fb0cd, 0x2fae62, 0x9a74ee, 0xdd57a8, 0xe58a35, 0xe0b48c, 0xa6dbe8, 0xa4ebc3, 0xcdb0ff,
    0xffb0de, 0xe9efa6, 0x3a68f0,
];
/// The same on a light board, where the second six are dull instead.
pub const LIGHT_COPPER: [u32; 14] = [
    0xd92e22, 0x92700c, 0x1587a3, 0x1f8a4c, 0x7c4fd2, 0xbb3c88, 0xbd6416, 0x74503a, 0x365a66, 0x3c5f4a, 0x55407a,
    0x73405a, 0x55592f, 0x2350d6,
];

/// The stock colour of a copper layer, counted from the top. The last one has the bottom's colour on boards of any size,
/// and those inside take theirs in turn.
pub fn copper_colour(stock: &[u32; 14], layer: usize, count: usize) -> u32 {
    match layer {
        0 => stock[0],
        _ if layer + 1 == count => stock[13],
        _ => stock[1 + (layer - 1) % 12],
    }
}

/// Every colour in the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub ground: Colour,
    pub board: Colour,
    pub grid: Colour,
    /// Of all layers but the active one, when they show in one tone.
    pub tone: Colour,
    /// The board's edge, connections still to route, part names.
    pub ink: Colour,
    pub faint: Colour,
    /// Rings of vias, and of pads that go through the board.
    pub ring: Colour,
    pub hole: Colour,
    /// Holes of vias, which can so be told from those that parts go into.
    pub via_hole: Colour,
    /// Lit pads and whatever is selected.
    pub gold: Colour,
    pub error: Colour,
    pub warning: Colour,
    /// What was added since an earlier version. What was removed takes `error`, and what changed `warning`.
    pub added: Colour,
    /// The box that selects.
    pub action: Colour,
    /// Around lit tracks.
    pub glow: Colour,
    /// Dark and light letters. On each colour of copper goes the one that reads better.
    pub letters: [Colour; 2],
    /// One for each of the board's layers. Missing ones take `faint`.
    pub layers: Vec<Colour>,
}

impl Theme {
    /// Flat copper on charcoal.
    pub fn dark(board: &Board) -> Self {
        const USER: [u32; 6] = [0xc9b27c, 0x7fb3a6, 0xa9a0d8, 0xd29a8a, 0x8fb0d6, 0xb4b98a];
        Self {
            ground: rgb(0x4b4c4f),
            board: rgb(0x2e2f32),
            tone: rgb(0x7d8a99),
            grid: rgb(0x5c5e63),
            ink: rgb(0xedeef0),
            faint: rgb(0x90949a),
            ring: rgb(0xb4b9bf),
            hole: rgb(0x1d1e20),
            via_hole: rgb(0x8c7a2e),
            gold: rgb(0xf0b93a),
            error: rgb(0xff7f6b),
            warning: rgb(0xf0a552),
            added: rgb(0x6cc788),
            action: rgb(0xf0b93a),
            glow: rgb(0xfff3cf),
            letters: [rgb(0x0a0b0d), rgb(0xffffff)],
            layers: layer_colours(
                board,
                &DARK_COPPER,
                &USER,
                rgb(0xedeef0),
                rgb(0xffe838),
                rgb(0xb65cff),
                rgb(0x90949a),
            ),
        }
    }

    /// Deep colours on a white ground.
    pub fn light(board: &Board) -> Self {
        const USER: [u32; 6] = [0x8a6d24, 0x2f7a6a, 0x6a5fae, 0x9c5240, 0x3f6ca0, 0x6c7236];
        Self {
            ground: rgb(0xdfe2e6),
            board: rgb(0xffffff),
            tone: rgb(0x8794a3),
            grid: rgb(0xc4c9d0),
            ink: rgb(0x16181c),
            faint: rgb(0x6d7278),
            ring: rgb(0x7b828a),
            hole: rgb(0xffffff),
            via_hole: rgb(0xe9dfa6),
            gold: rgb(0xd99a00),
            error: rgb(0xc8321c),
            warning: rgb(0x9a4b00),
            added: rgb(0x2e7d3c),
            action: rgb(0xb98412),
            glow: rgb(0x13211f),
            letters: [rgb(0x0a0b0d), rgb(0xffffff)],
            layers: layer_colours(
                board,
                &LIGHT_COPPER,
                &USER,
                rgb(0x16181c),
                rgb(0x2e2400),
                rgb(0x8e3fd0),
                rgb(0x6d7278),
            ),
        }
    }

    /// Letters that can be read on a colour. Dark ones have to be clearly better, as they look duller than they
    /// measure on strong red and blue.
    pub(crate) fn letters_on(&self, copper: Colour) -> Palette {
        let [dark, light] = self.letters.map(|letters| contrast(letters, copper));
        if dark > light * 1.3 {
            Palette::DarkLetters
        } else {
            Palette::LightLetters
        }
    }
}

fn layer_colours(
    board: &Board,
    copper: &[u32; 14],
    user: &[u32; 6],
    edge: Colour,
    silk: Colour,
    mask: Colour,
    faint: Colour,
) -> Vec<Colour> {
    let count = board.copper().count();
    let (mut coppers, mut users) = (0, 0);
    let colour = |l: &Layer| match l.kind {
        LayerKind::Copper(_) => {
            coppers += 1;
            rgb(copper_colour(copper, coppers - 1, count))
        }
        LayerKind::Silk => silk,
        LayerKind::Mask => mask,
        LayerKind::Paste => faded(0x9aa4ad, 0.6),
        LayerKind::Adhesive => faded(0x4f8f8b, 0.7),
        LayerKind::Edge => edge,
        LayerKind::Courtyard | LayerKind::Fab | LayerKind::Margin => faint,
        LayerKind::User => {
            users += 1;
            rgb(user[(users - 1) % user.len()])
        }
    };
    board.layers.iter().map(colour).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_layers_of_a_board_with_14_look_alike() {
        for stock in [DARK_COPPER, LIGHT_COPPER] {
            let all: Vec<[f32; 4]> = (0..14).map(|i| rgb(copper_colour(&stock, i, 14))).collect();
            for (i, a) in all.iter().enumerate() {
                for b in &all[..i] {
                    let apart = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                    assert!(apart > 0.05, "{a:?} {b:?} {apart}");
                }
            }
        }
        assert_eq!(copper_colour(&DARK_COPPER, 0, 1), DARK_COPPER[0]);
        assert_eq!(copper_colour(&DARK_COPPER, 1, 2), DARK_COPPER[13]);
        assert_eq!(copper_colour(&DARK_COPPER, 13, 32), DARK_COPPER[1]);
    }

    #[test]
    fn silkscreen_and_vias_stand_out_from_copper() {
        for (new, copper) in [
            (Theme::dark as fn(&Board) -> Theme, DARK_COPPER),
            (Theme::light, LIGHT_COPPER),
        ] {
            let silkscreen = Layer {
                name: "F.SilkS".into(),
                title: None,
                kind: LayerKind::Silk,
                side: Side::Top,
            };
            let board = Board {
                layers: vec![silkscreen].into(),
                ..Board::default()
            };
            let theme = new(&board);
            for ground in [rgb(copper[0]), rgb(copper[13]), theme.board] {
                let found = contrast(theme.layers[0], ground);
                assert!(found > 2.0, "silkscreen on {ground:?}: {found}");
            }
            for beside in [rgb(copper[0]), theme.via_hole] {
                let found = contrast(theme.ring, beside);
                assert!(found > 1.2, "ring on {beside:?}: {found}");
            }
            // The names on a via lie partly on its hole.
            let found = contrast(theme.letters[0], theme.via_hole);
            assert!(found > 4.0, "letters on a hole: {found}");
        }
    }

    #[test]
    fn names_can_be_read_on_every_colour_of_copper() {
        for theme in [Theme::dark, Theme::light].map(|new| new(&Board::default())) {
            let copper = if theme.board[0] < 0.5 {
                DARK_COPPER
            } else {
                LIGHT_COPPER
            };
            let all = copper.map(rgb).into_iter().chain([theme.ring, theme.gold]);
            for colour in all {
                let letters = match theme.letters_on(colour) {
                    Palette::DarkLetters => theme.letters[0],
                    _ => theme.letters[1],
                };
                assert!(contrast(letters, colour) > 4.0, "{letters:?} on {colour:?}");
            }
        }
    }
}
