use std::sync::Arc;

use super::*;
use crate::colour::rgb;

const ALL: [(Ready, bool); 5] = [
    (Ready::Standard, true),
    (Ready::Standard, false),
    (Ready::Calm, true),
    (Ready::Calm, false),
    (Ready::DarkBoard, false),
];

/// Copper on both sides, and printing on the top.
fn board() -> Board {
    let layer = |name: &str, kind, side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let copper = LayerKind::Copper(CopperUse::Signal);
    Board {
        layers: Arc::new(vec![
            layer("F.Cu", copper, Side::Top),
            layer("B.Cu", copper, Side::Bottom),
            layer("F.SilkS", LayerKind::Silk, Side::Top),
        ]),
        ..Board::default()
    }
}

#[test]
fn no_two_layers_of_a_board_with_14_look_alike() {
    for (ready, is_dark) in ALL {
        let all: Vec<_> = (0..14).map(|i| rgb(copper_colour(ready, is_dark, i, 14))).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[..i] {
                let apart = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                assert!(apart > 0.05, "{ready:?} {a:?} {b:?} {apart}");
            }
        }
        let of = |layer, count| copper_colour(ready, is_dark, layer, count);
        assert_eq!((of(0, 1), of(1, 2)), (of(0, 14), of(13, 14)));
        assert_eq!(of(13, 32), of(1, 14));
    }
}

#[test]
fn silkscreen_and_vias_stand_out_from_copper() {
    for (ready, is_dark) in ALL {
        let board = board();
        let theme = Theme::ready(ready, is_dark, &board);
        for ground in [theme.layers[0], theme.layers[1], theme.board] {
            // Calm printing is quiet on purpose.
            let least = if ready == Ready::Calm { 1.5 } else { 2.0 };
            let found = contrast(theme.layers[2], ground);
            assert!(found > least, "{ready:?}, silkscreen on {ground:?}: {found}");
        }
        assert!(theme.can_read_print(LayerId(2), &board), "{ready:?}");
        let via = theme.via_on(LayerId(0), &board);
        // Those in the colour of the layer have a rim instead.
        let found = contrast(via, theme.via_hole);
        assert!(
            found > 1.2 || theme.via_rim[3] > 0.5,
            "{ready:?}, ring on hole: {found}"
        );
        // The names on a via lie partly on its hole.
        assert!(theme.reads(theme.letters_on(via), theme.via_hole), "{ready:?}");
    }
}

#[test]
fn calm_vias_have_the_colour_of_the_layer_in_front() {
    let board = board();
    let calm = Theme::ready(Ready::Calm, true, &board);
    assert_eq!(calm.via_on(LayerId(0), &board), calm.layers[0]);
    assert_eq!(calm.via_on(LayerId(1), &board), calm.layers[1]);
    // Printing is no copper.
    assert_eq!(calm.via_on(LayerId(2), &board), calm.ring);
    let standard = Theme::dark(&board);
    assert_eq!(standard.via_on(LayerId(1), &board), standard.ring);
}

#[test]
fn names_can_be_read_on_every_colour() {
    let greys = (0..=255).map(|v| rgb(v << 16 | v << 8 | v));
    let strong = [0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff].map(rgb);
    let theme = Theme::dark(&board());
    let stock = ALL.iter().flat_map(|&(ready, is_dark)| {
        let theme = Theme::ready(ready, is_dark, &board());
        [theme.ring, theme.gold]
            .into_iter()
            .chain((0..14).map(move |i| rgb(copper_colour(ready, is_dark, i, 14))))
    });
    for colour in greys.chain(strong).chain(stock) {
        let letters = match theme.letters_on(colour) {
            Palette::DarkLetters => theme.letters[0],
            _ => theme.letters[1],
        };
        let found = contrast(letters, colour);
        assert!(found > 3.8, "{letters:?} on {colour:?}: {found}");
    }
}

#[test]
fn names_have_something_round_them_that_they_can_be_read_on() {
    let extremes = [0x000000, 0xffffff, 0x808080].map(rgb);
    for ground in extremes {
        for board_colour in extremes {
            for ink in [rgb(0x0a0b0d), rgb(0xffffff)] {
                let theme = Theme {
                    ground,
                    board: board_colour,
                    ink,
                    ..Theme::dark(&board())
                };
                assert!(
                    contrast(theme.halo(), ink) >= 4.5,
                    "{ground:?} {board_colour:?} {ink:?}"
                );
            }
        }
    }
}

#[test]
fn printing_in_the_colour_of_its_copper_cannot_be_read() {
    let board = board();
    let mut theme = Theme::dark(&board);
    assert!(theme.can_read_print(LayerId(2), &board));
    theme.layers[2] = theme.layers[0];
    assert!(!theme.can_read_print(LayerId(2), &board));
    theme.layers[2] = theme.board;
    assert!(!theme.can_read_print(LayerId(2), &board));
}
