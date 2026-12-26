//! The copper of the large board (figure 3.8), measured to 0.3 mm. The figure is 1 % higher than the 178 mm of its note.

use super::package::PITCH;
use super::tracks::{path, row};
use crate::*;

/// Every track, on both sides. The drawing shows 2 pixels, and the share of copper around a part in figure 4.13, 2 × 86.6
/// over 385, gives the same.
const WIDE: f64 = 0.3;

/// The middle of the part called by a letter. Seen from the parts with the connectors below, A is at the upper right
/// (figure 3.6).
pub(super) fn middle(letter: char) -> [f64; 2] {
    let i = letter as u32 - 'A' as u32;
    [116.5 + 45.2 * (2.0 - (i % 5) as f64), 35.6 + 45.1 * (i / 5) as f64]
}

/// The board without parts.
pub(super) fn bare() -> Board {
    let mut b = board(2, 35.0, 1.6);
    edge(&mut b, slab(0.0, 0.0, 233.0, 178.0));
    for letter in 'A'..='O' {
        around(&mut b, middle(letter));
        behind(&mut b, letter);
    }
    b
}

/// On the side of the parts: 42 tracks at each side of one, from its feet outwards.
fn around(b: &mut Board, [x, y]: [f64; 2]) {
    for along in row(42, PITCH, 0.0) {
        for (from, to) in [(-14.72, -21.1), (14.72, 21.1)] {
            path(b, F, WIDE, &[[x + along, y + from], [x + along, y + to]]);
            path(b, F, WIDE, &[[x + from, y + along], [x + to, y + along]]);
        }
    }
    // The left and the right one of the six holes lie a little outside.
    for side in [-12.1, 12.1] {
        path(b, F, WIDE, &[[x + side, y + 21.1], [x + side, y + 22.3]]);
    }
}

/// On the other side: six plated holes for each part, and eight tracks from there down to the connectors. Holes of 0.6 mm
/// are a guess. Below the last row the tracks run aslant to the pins of the connectors, and here straight down.
fn behind(b: &mut Board, letter: char) {
    let [x, y] = middle(letter);
    // The figure shows this side from behind, and so do the places below, from the middle of the part.
    let at = |[across, down]: [f64; 2]| [x - across, y + down];
    let low = 170.0 - y;
    for hole in [
        [3.9, -21.3],
        [5.5, -21.3],
        [-12.1, 22.3],
        [3.0, 21.3],
        [4.5, 21.3],
        [12.1, 22.3],
    ] {
        let [x, y] = at(hole);
        via(b, A, Point::mm(x, y), 1.1, 0.6);
    }
    let tracks: Vec<Vec<[f64; 2]>> = match letter {
        'A'..='E' => vec![
            vec![[5.5, -21.8], [21.9, -21.8], [21.9, low]],
            vec![[3.9, -20.8], [21.15, -20.8], [21.15, low]],
            vec![[-12.5, 22.3], [-12.5, 9.9], [20.4, 9.9], [20.4, low]],
            vec![[-11.6, 22.3], [-11.6, 10.9], [19.7, 10.9], [19.7, low]],
            vec![[3.0, 21.3], [3.0, 17.9], [18.95, 17.9], [18.95, low]],
            vec![[4.5, 21.3], [4.5, 18.9], [18.2, 18.9], [18.2, low]],
            vec![[12.1, 22.3], [13.6, 24.0], [13.6, low]],
            vec![[12.4, 21.9], [14.4, 23.9], [14.4, low]],
        ],
        'F'..='J' => vec![
            vec![[3.9, -21.8], [-21.7, -21.8], [-21.7, low]],
            vec![[5.5, -20.8], [-20.8, -20.8], [-20.8, low]],
            vec![[4.5, 21.3], [4.5, 17.9], [-20.1, 17.9], [-20.1, low]],
            vec![[3.0, 21.3], [3.0, 18.9], [-19.4, 18.9], [-19.4, low]],
            vec![[-12.1, 21.9], [-18.7, 21.9], [-18.7, low]],
            vec![[-12.1, 22.8], [-17.9, 22.8], [-17.9, low]],
            vec![[12.1, 22.0], [-9.1, 22.0], [-14.1, 27.0], [-14.1, low]],
            vec![[12.1, 22.7], [-8.8, 22.7], [-13.4, 27.3], [-13.4, low]],
        ],
        _ => vec![
            vec![[3.9, -21.3], [0.3, -17.0], [0.3, low]],
            vec![[5.5, -21.3], [5.8, low]],
            vec![[-12.5, 22.3], [-12.5, low]],
            vec![[-11.7, 22.3], [-11.7, low]],
            vec![[3.0, 21.3], [3.0, low]],
            vec![[4.5, 21.3], [4.5, low]],
            vec![[11.7, 22.3], [11.7, low]],
            vec![[12.5, 22.3], [12.5, low]],
        ],
    };
    for places in tracks {
        let places: Vec<_> = places.into_iter().map(at).collect();
        path(b, B, WIDE, &places);
    }
}
