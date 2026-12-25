//! The outlines of all letters as numbers for the graphics card.

use std::sync::LazyLock;

use ecad_text::plex::{Letter, weight};

/// How many places there are in a row of the picture that holds the numbers.
pub const WIDE: u32 = 1024;

// The shader knows these three too.
/// Parts of a unit of the font.
const FINE: f64 = 8.0;
/// Where the lowest band starts and how high each is, in units of the font.
const LOWEST: f64 = -250.0;
const HIGH: f64 = 75.0;
/// How many bands there are.
const BANDS: usize = 16;

/// Places in front of the curves for each letter.
pub const HEAD: usize = 2 + BANDS / 4;

/// Four numbers for each place, in rows of [`WIDE`].
///
/// First come [`HEAD`] places for each letter, those of the semi-bold weight after the regular ones: the box around
/// it, where its curves start, and how much further on those of each band across it do, with those of the band above. So
/// where a pixel is less high than a band only a few curves are gone through.
///
/// Each curve has two places: how high its start and end are and how far along, then the point it bends towards. It lies
/// within the box between its ends, so mostly the first place is enough. Those with the lowest end come first.
pub fn packed() -> &'static [[i16; 4]] {
    static ALL: LazyLock<Vec<[i16; 4]>> = LazyLock::new(|| {
        let letters: Vec<&Letter> = [false, true].iter().flat_map(|bold| &weight(*bold).letters).collect();
        let mut out = vec![[0; 4]; HEAD * letters.len()];
        for (i, letter) in letters.iter().enumerate() {
            let start = out.len();
            let all = curves(letter);
            add(&mut out, all.iter());
            let mut bands = [0; BANDS];
            for (band, further) in bands.iter_mut().enumerate() {
                *further = (out.len() - start) as i16;
                let [low, high] = band_ends(band);
                add(
                    &mut out,
                    all.iter().filter(|c| lowest(c) < high && c[0][0].max(c[0][1]) > low),
                );
            }
            let [low, high] = [letter.min, letter.max].map(|corner| corner.map(fine));
            let head = &mut out[HEAD * i..HEAD * (i + 1)];
            head[0] = [low[0], low[1], high[0], high[1]];
            head[1] = [(start & 0x7fff) as i16, (start >> 15) as i16, 0, 0];
            head[2..].as_flattened_mut().copy_from_slice(&bands);
        }
        out.resize(out.len().next_multiple_of(WIDE as usize), [0; 4]);
        out
    });
    &ALL
}

type Curve = [[i16; 4]; 2];

fn add<'a>(out: &mut Vec<[i16; 4]>, curves: impl Iterator<Item = &'a Curve>) {
    out.extend(curves.flatten());
    // Nothing is this high, so here the shader stops.
    out.extend([[i16::MAX; 4]; 2]);
}

/// From the start of a band to the end of the one above it. The outer ones go on for ever.
fn band_ends(band: usize) -> [i16; 2] {
    let end = |i: usize| fine(LOWEST + i as f64 * HIGH);
    [
        if band == 0 { i16::MIN } else { end(band) },
        if band + 2 >= BANDS { i16::MAX } else { end(band + 2) },
    ]
}

fn fine(v: f64) -> i16 {
    (v * FINE).round() as i16
}

/// The curves of a letter in pieces that turn back neither across nor up. Level ones cover nothing.
fn curves(letter: &Letter) -> Vec<Curve> {
    let pieces = letter.curves.iter().flat_map(|&c| cut(c, 1)).flat_map(|c| cut(c, 0));
    let mut out: Vec<Curve> = pieces
        .map(|curve| {
            let [a, past, b] = curve.map(|p| p.map(fine));
            let past = [0, 1].map(|i| past[i].clamp(a[i].min(b[i]), a[i].max(b[i])));
            [[a[1], b[1], a[0], b[0]], [past[1], past[0], 0, 0]]
        })
        .filter(|c| c[0][0] != c[0][1])
        .collect();
    out.sort_by_key(lowest);
    out
}

fn lowest(curve: &Curve) -> i16 {
    curve[0][0].min(curve[0][1])
}

/// Cuts a curve where it turns back, looking only across or only up.
fn cut(curve: [[f64; 2]; 3], way: usize) -> impl Iterator<Item = [[f64; 2]; 3]> {
    let [a, past, b] = curve;
    let turn = (a[way] - past[way]) / (a[way] - 2.0 * past[way] + b[way]);
    let turns = turn > 0.0 && turn < 1.0;
    let between = |p: [f64; 2], q: [f64; 2]| [0, 1].map(|i| p[i] + (q[i] - p[i]) * turn);
    let (near, far) = (between(a, past), between(past, b));
    let top = between(near, far);
    let parts = if turns {
        [Some([a, near, top]), Some([top, far, b])]
    } else {
        [Some(curve), None]
    };
    parts.into_iter().flatten()
}
