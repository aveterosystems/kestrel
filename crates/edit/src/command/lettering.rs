//! What a text on the board says and how its letters look, each changed on its own.

use std::{ops::RangeInclusive, sync::Arc};

use ecad_model::*;

use super::Error;
use super::draft::Draft;

/// A property of a text on the board and its new value.
#[derive(Clone, Debug, PartialEq)]
pub enum TextSetting {
    /// What it says, with its variables such as `${REFERENCE}` as written.
    Words(Arc<str>),
    /// Of a letter. Letters are as wide as they are high, as KiCad makes them.
    Height(Nm),
    /// Of the strokes of the letters.
    Thickness(Nm),
    Bold(bool),
    Italic(bool),
    /// Which side of it stands at its place.
    Align(HAlign),
    /// Read from the other side of the board.
    Mirrored(bool),
}

/// The bounds KiCad keeps letters to, from `TEXT_MIN_SIZE_MM` and `TEXT_MAX_SIZE_MM` in `include/eda_text.h`.
pub(crate) const LETTER_HEIGHTS: RangeInclusive<Nm> = MM / 1000..=250 * MM;
/// What is said of other heights.
pub(crate) const NO_SUCH_HEIGHT: &str = "The text height must be 0.001 to 250 mm.";

/// Changes a text. False when the item is not a text of the board.
pub(super) fn set_text(draft: &mut Draft, text: u32, to: &TextSetting) -> Result<bool, Error> {
    let mut changed = draft.board.texts[text as usize].clone();
    let style = &mut changed.style;
    match to {
        TextSetting::Words(words) if words.trim().is_empty() => {
            return Err(Error::Unfit("The text can't be empty."));
        }
        TextSetting::Words(words) => changed.text = words.clone(),
        TextSetting::Height(height) => {
            check_size(*height)?;
            style.size = (*height, *height);
        }
        TextSetting::Thickness(thickness) => {
            if *thickness <= 0 || *thickness > style.size.0.min(style.size.1) / 2 {
                return Err(Error::Unfit(
                    "The thickness must be greater than 0 and at most half the height.",
                ));
            }
            style.thickness = Some(*thickness);
        }
        TextSetting::Bold(on) => style.bold = *on,
        TextSetting::Italic(on) => style.italic = *on,
        TextSetting::Align(h) => style.h = *h,
        TextSetting::Mirrored(on) => style.mirrored = *on,
    }
    // Outlines the file worked out for the letters no longer hold, and KiCad works them out again.
    changed.outlines = None;
    *draft.text(text) = changed;
    Ok(true)
}

/// Whether letters of this height can be drawn and saved.
pub(super) fn check_size(height: Nm) -> Result<(), Error> {
    if LETTER_HEIGHTS.contains(&height) {
        Ok(())
    } else {
        Err(Error::Unfit(NO_SUCH_HEIGHT))
    }
}

/// Whether a text on this layer is read from below, so its letters are mirrored.
pub fn is_read_from_below(board: &Board, layer: LayerId) -> bool {
    board
        .layers
        .get(layer.0 as usize)
        .is_some_and(|l| l.side == Side::Bottom)
}
