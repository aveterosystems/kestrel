//! The ready-made colours of a board. Whoever wants others starts from one of them.

use ecad_model::*;

use super::Theme;
use crate::colour::{Colour, faded, rgb};

/// Which of the ready-made colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ready {
    /// Yellow printing and grey vias.
    #[default]
    Standard,
    /// Pale printing, and vias in the colour of the layer in front.
    Calm,
    /// The board of the dark window in a light one.
    DarkBoard,
}

/// Colours of copper layers: the top one, those inside, and the bottom one. The first six inside are strong and the next
/// six pale, so that boards of up to 14 layers have no colour twice. On a light board the second six are dull instead.
type Copper = [u32; 14];

const DARK: Copper = [
    0xea3427, 0xbd8a17, 0x2fb0cd, 0x2fae62, 0x9a74ee, 0xdd57a8, 0xe58a35, 0xe0b48c, 0xa6dbe8, 0xa4ebc3, 0xcdb0ff,
    0xffb0de, 0xe9efa6, 0x3a68f0,
];
const LIGHT: Copper = [
    0xd92e22, 0x92700c, 0x1587a3, 0x1f8a4c, 0x7c4fd2, 0xbb3c88, 0xbd6416, 0x74503a, 0x365a66, 0x3c5f4a, 0x55407a,
    0x73405a, 0x55592f, 0x2350d6,
];
const DARK_CALM: Copper = [
    0xea3427, 0x2fae62, 0x9a74ee, 0x2fb0cd, 0xdd57a8, 0xa9b832, 0xe58a35, 0xa4ebc3, 0xcdb0ff, 0xa6dbe8, 0xffb0de,
    0xe9efa6, 0xe0b48c, 0x3a68f0,
];
const LIGHT_CALM: Copper = [
    0xd92e22, 0x1f8a4c, 0x7c4fd2, 0x1587a3, 0xbb3c88, 0x717f14, 0xbd6416, 0x3c5f4a, 0x55407a, 0x365a66, 0x73405a,
    0x55592f, 0x74503a, 0x2350d6,
];

/// The colour of a copper layer, counted from the top. The last one has the bottom's colour on boards of any size, and
/// those inside take theirs in turn. `is_dark` is whether the window is.
pub fn copper_colour(ready: Ready, is_dark: bool, layer: usize, count: usize) -> u32 {
    let stock = match (ready, is_dark) {
        (Ready::Standard, false) => LIGHT,
        (Ready::Calm, true) => DARK_CALM,
        (Ready::Calm, false) => LIGHT_CALM,
        (Ready::Standard, true) | (Ready::DarkBoard, _) => DARK,
    };
    match layer {
        0 => stock[0],
        _ if layer + 1 == count => stock[13],
        _ => stock[1 + (layer - 1) % 12],
    }
}

impl Theme {
    /// Ready-made colours, for a dark or a light window.
    pub fn ready(ready: Ready, is_dark: bool, board: &Board) -> Self {
        let mut theme = match (ready, is_dark) {
            (Ready::DarkBoard, false) => {
                let Self { ground, grid, .. } = light(board);
                Self {
                    ground,
                    grid,
                    ..dark(board)
                }
            }
            (_, true) => dark(board),
            (_, false) => light(board),
        };
        if ready == Ready::Calm {
            theme.via = None;
            let [print, rim, hole] = if is_dark {
                [faded(0xd6d5cb, 0.8), faded(0x2e2f32, 0.55), rgb(0x63642f)]
            } else {
                [faded(0x3f434a, 0.85), faded(0xffffff, 0.55), rgb(0x7d782f)]
            };
            (theme.via_rim, theme.via_hole) = (rim, hole);
            for (l, colour) in board.layers.iter().zip(&mut theme.layers) {
                if l.kind == LayerKind::Silk {
                    *colour = print;
                }
            }
        }
        let count = board.copper().count();
        for (i, l) in board.copper().enumerate() {
            theme.layers[l.0 as usize] = rgb(copper_colour(ready, is_dark, i, count));
        }
        theme
    }
}

/// Flat copper on charcoal.
fn dark(board: &Board) -> Theme {
    const USER: [u32; 6] = [0xc9b27c, 0x7fb3a6, 0xa9a0d8, 0xd29a8a, 0x8fb0d6, 0xb4b98a];
    Theme {
        ground: rgb(0x4b4c4f),
        board: rgb(0x2e2f32),
        tone: rgb(0x7d8a99),
        grid: rgb(0x5c5e63),
        ink: rgb(0xedeef0),
        faint: rgb(0x90949a),
        ring: rgb(0xb4b9bf),
        via: Some(rgb(0xb4b9bf)),
        via_rim: faded(0x2e2f32, 0.0),
        hole: rgb(0x1d1e20),
        via_hole: rgb(0x8c7a2e),
        gold: rgb(0xf0b93a),
        error: rgb(0xff7f6b),
        warning: rgb(0xf0a552),
        added: rgb(0x6cc788),
        action: rgb(0xf0b93a),
        glow: rgb(0xfff3cf),
        letters: [rgb(0x0a0b0d), rgb(0xffffff)],
        layers: layer_colours(board, &USER, rgb(0xedeef0), rgb(0xffe838), rgb(0xb65cff), rgb(0x90949a)),
    }
}

/// Deep colours on a white ground.
fn light(board: &Board) -> Theme {
    const USER: [u32; 6] = [0x8a6d24, 0x2f7a6a, 0x6a5fae, 0x9c5240, 0x3f6ca0, 0x6c7236];
    Theme {
        ground: rgb(0xdfe2e6),
        board: rgb(0xffffff),
        tone: rgb(0x8794a3),
        grid: rgb(0xc4c9d0),
        ink: rgb(0x16181c),
        faint: rgb(0x6d7278),
        ring: rgb(0x7b828a),
        via: Some(rgb(0x7b828a)),
        via_rim: faded(0xffffff, 0.0),
        hole: rgb(0xffffff),
        via_hole: rgb(0xe9dfa6),
        gold: rgb(0xd99a00),
        error: rgb(0xc8321c),
        warning: rgb(0x9a4b00),
        added: rgb(0x2e7d3c),
        action: rgb(0xb98412),
        glow: rgb(0x13211f),
        letters: [rgb(0x0a0b0d), rgb(0xffffff)],
        layers: layer_colours(board, &USER, rgb(0x16181c), rgb(0x2e2400), rgb(0x8e3fd0), rgb(0x6d7278)),
    }
}

/// Those of all layers but copper, which gets its own later.
fn layer_colours(
    board: &Board,
    user: &[u32; 6],
    edge: Colour,
    silk: Colour,
    mask: Colour,
    faint: Colour,
) -> Vec<Colour> {
    let mut users = 0;
    let colour = |l: &Layer| match l.kind {
        LayerKind::Silk => silk,
        LayerKind::Mask => mask,
        LayerKind::Paste => faded(0x9aa4ad, 0.6),
        LayerKind::Adhesive => faded(0x4f8f8b, 0.7),
        LayerKind::Edge => edge,
        LayerKind::Copper(_) | LayerKind::Courtyard | LayerKind::Fab | LayerKind::Margin => faint,
        LayerKind::User => {
            users += 1;
            rgb(user[(users - 1) % user.len()])
        }
    };
    board.layers.iter().map(colour).collect()
}
