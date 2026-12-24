//! The colours of a board.

use ecad_model::*;

use crate::colour::{Colour, faded, rgb};

/// Every colour in the picture. The two built-in ones come from the approved mockup.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub ground: Colour,
    pub board: Colour,
    pub grid: Colour,
    /// The board's edge, connections still to route, part names.
    pub ink: Colour,
    pub faint: Colour,
    /// Rings of pads and vias that go through the board.
    pub ring: Colour,
    /// Lit pads and whatever is selected.
    pub gold: Colour,
    pub error: Colour,
    pub warning: Colour,
    /// The box that selects.
    pub action: Colour,
    /// Around lit tracks.
    pub glow: Colour,
    pub on_copper: Colour,
    pub on_gold: Colour,
    /// One for each of the board's layers. Missing ones take `faint`.
    pub layers: Vec<Colour>,
}

impl Theme {
    /// Bright copper on a dark ground.
    pub fn dark(board: &Board) -> Self {
        const COPPER: [u32; 8] = [
            0xe2533f, 0x5dbb63, 0xb18af0, 0x35b7cb, 0xe477b5, 0xb2bd40, 0x8a97f7, 0x3f86f2,
        ];
        const USER: [u32; 6] = [0xc9b27c, 0x7fb3a6, 0xa9a0d8, 0xd29a8a, 0x8fb0d6, 0xb4b98a];
        Self {
            ground: rgb(0x121418),
            board: rgb(0x1b1d21),
            grid: rgb(0x3a3e44),
            ink: rgb(0xedeef0),
            faint: rgb(0x90949a),
            ring: rgb(0xd9a640),
            gold: rgb(0xf0b93a),
            error: rgb(0xff7f6b),
            warning: rgb(0xf0a552),
            action: rgb(0xf0b93a),
            glow: rgb(0xfff3cf),
            on_copper: rgb(0x0d0e10),
            on_gold: rgb(0x0d0e10),
            layers: layer_colours(
                board,
                &COPPER,
                &USER,
                rgb(0xedeef0),
                faded(0xd5d9db, 0.85),
                rgb(0x90949a),
            ),
        }
    }

    /// Deep colours on a white ground.
    pub fn light(board: &Board) -> Self {
        const COPPER: [u32; 8] = [
            0xc4472a, 0x2a8a4a, 0x7a4cc2, 0x17809a, 0xb03f7f, 0x667a16, 0x5061c8, 0x1b62c2,
        ];
        const USER: [u32; 6] = [0x8a6d24, 0x2f7a6a, 0x6a5fae, 0x9c5240, 0x3f6ca0, 0x6c7236];
        Self {
            ground: rgb(0xfbfcfe),
            board: rgb(0xffffff),
            grid: rgb(0xc4c9d0),
            ink: rgb(0x16181c),
            faint: rgb(0x6d7278),
            ring: rgb(0xb98412),
            gold: rgb(0xd99a00),
            error: rgb(0xc8321c),
            warning: rgb(0x9a4b00),
            action: rgb(0xb98412),
            glow: rgb(0x13211f),
            on_copper: rgb(0xffffff),
            on_gold: rgb(0x0d0e10),
            layers: layer_colours(
                board,
                &COPPER,
                &USER,
                rgb(0x16181c),
                faded(0x5b6670, 0.9),
                rgb(0x6d7278),
            ),
        }
    }
}

fn layer_colours(
    board: &Board,
    copper: &[u32; 8],
    user: &[u32; 6],
    edge: Colour,
    silk: Colour,
    faint: Colour,
) -> Vec<Colour> {
    let last = board.copper().last();
    let (mut inner, mut users) = (0, 0);
    let next = |list: &[u32], n: &mut usize| {
        *n += 1;
        rgb(list[(*n - 1) % list.len()])
    };
    let colour = |(i, l): (usize, &Layer)| match l.kind {
        LayerKind::Copper(_) if Some(LayerId(i as u8)) == last && i > 0 => rgb(copper[7]),
        LayerKind::Copper(_) if l.side == Side::Top => rgb(copper[0]),
        LayerKind::Copper(_) => next(&copper[1..7], &mut inner),
        LayerKind::Silk => silk,
        LayerKind::Mask => faded(0xa066d3, 0.6),
        LayerKind::Paste => faded(0x9aa4ad, 0.6),
        LayerKind::Adhesive => faded(0x4f8f8b, 0.7),
        LayerKind::Edge => edge,
        LayerKind::Courtyard | LayerKind::Fab | LayerKind::Margin => faint,
        LayerKind::User => next(user, &mut users),
    };
    board.layers.iter().enumerate().map(colour).collect()
}
