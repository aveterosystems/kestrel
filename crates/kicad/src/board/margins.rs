//! Mask and paste sizes that a pad or a footprint sets for itself.

use ecad_model::Nm;

use super::reader::Reader;
use crate::Node;
use crate::values::{first_length, first_number};

#[derive(Clone, Copy, Default)]
pub(super) struct Margins {
    pub mask: Option<Nm>,
    pub paste: Option<Nm>,
    pub paste_ratio: Option<f64>,
}

impl Margins {
    pub fn is_margin(word: Node) -> bool {
        matches!(
            word.head(),
            b"solder_mask_margin" | b"solder_paste_margin" | b"solder_paste_margin_ratio" | b"solder_paste_ratio"
        )
    }

    /// Takes in a word that [`Margins::is_margin`] accepts.
    pub fn read(&mut self, word: Node, reader: &Reader) {
        match word.head() {
            b"solder_mask_margin" => self.mask = reader.own_value(first_length(word)),
            b"solder_paste_margin" => self.paste = reader.own_value(first_length(word)),
            _ => self.paste_ratio = reader.own_value(first_number(word)),
        }
    }

    /// These, with those of the footprint where the pad has none.
    pub fn or(self, footprint: &Self) -> Self {
        Self {
            mask: self.mask.or(footprint.mask),
            paste: self.paste.or(footprint.paste),
            paste_ratio: self.paste_ratio.or(footprint.paste_ratio),
        }
    }
}
