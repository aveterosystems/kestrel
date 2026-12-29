//! Words that a lighter band runs over, for something that is under way. It moves calmly, as it can go on for minutes.

use std::{ops::Range, time::Instant};

use gpui::{App, HighlightStyle, SharedString, StyledText, Window};

use super::motion::{again_after, ms};
use crate::theme::Theme;

/// How long the band takes to come round again, in seconds.
const ROUND: f32 = 2.4;
/// Half as wide as the band, in letters.
const HALF: f32 = 9.;
/// How many letters it goes on past the end, so that it rests between two rounds.
const REST: f32 = 14.;
/// The steps from the usual colour to the lightest.
const SHADES: u8 = 6;

/// All that shimmer at once do so together.
struct Shimmers(Instant);

/// Words in `ink3` with a band of `ink` going over them. Without motion they are in `ink`.
pub(crate) fn shimmering(
    words: impl Into<SharedString>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> StyledText {
    let words = words.into();
    let style = |shade: u8| HighlightStyle {
        color: Some(
            theme
                .ink3
                .blend(theme.ink.opacity(f32::from(shade) / f32::from(SHADES))),
        ),
        ..Default::default()
    };
    if cx.reduce_motion() {
        return StyledText::new(words.clone()).with_highlights([(0..words.len(), style(SHADES))]);
    }
    let since = window.use_keyed_state("shimmers", cx, |_, _| Shimmers(Instant::now()));
    let round = (since.read(cx).0.elapsed().as_secs_f32() / ROUND).fract();
    again_after(ms(60), "shimmers on", window, cx);
    let bands = bands(&words, round);
    StyledText::new(words).with_highlights(bands.into_iter().map(|(place, shade)| (place, style(shade))))
}

/// Which letters have which shade, `round` being how far the band has come, from 0 to 1.
fn bands(words: &str, round: f32) -> Vec<(Range<usize>, u8)> {
    let count = words.chars().count() as f32;
    let middle = -HALF + round * (count + 2. * HALF + REST);
    let mut out: Vec<(Range<usize>, u8)> = vec![];
    for (at, (start, letter)) in words.char_indices().enumerate() {
        let near = (1. - (at as f32 - middle).abs() / HALF).max(0.);
        // Eased, so that the band has no edge.
        let shade = (near * near * (3. - 2. * near) * f32::from(SHADES)).round() as u8;
        let end = start + letter.len_utf8();
        match out.last_mut() {
            Some((place, last)) if *last == shade => place.end = end,
            _ => out.push((start..end, shade)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_band_goes_over_the_words_and_leaves_them() {
        let words = "Placing 12 parts beside the 10 µF of U3";
        let lightest = |round: f32| {
            let all = bands(words, round);
            // Each letter once, and never between the bytes of one.
            assert_eq!(all.first().unwrap().0.start, 0);
            assert_eq!(all.last().unwrap().0.end, words.len());
            assert!(all.windows(2).all(|two| two[0].0.end == two[1].0.start));
            assert!(all.iter().all(|(place, _)| words.get(place.clone()).is_some()));
            all.into_iter().max_by_key(|(_, shade)| *shade).unwrap()
        };
        assert_eq!(lightest(0.).1, 0, "it comes in from the left");
        let (early, late) = (lightest(0.3), lightest(0.6));
        assert_eq!([early.1, late.1], [SHADES; 2]);
        assert!(early.0.start < late.0.start);
        assert_eq!(lightest(0.999).1, 0, "and is gone before it comes again");
        assert!(bands("", 0.5).is_empty());
    }
}
