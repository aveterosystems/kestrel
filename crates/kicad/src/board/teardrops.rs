//! What a pad or via says of its teardrops, as `parseTEARDROP_PARAMETERS` reads it.

use ecad_model::Teardrop;

use crate::Node;
use crate::values::{first_length, first_number};

/// The settings in a `(teardrops ...)` list. A word that is missing keeps KiCad's default, except the three that
/// KiCad takes as off when a list does not name them.
pub(crate) fn read_teardrop(list: Node) -> Teardrop {
    let mut teardrop = Teardrop {
        enabled: false,
        two_segments: false,
        in_areas: true,
        ..Teardrop::default()
    };
    for word in list.args() {
        match word.word() {
            b"enabled" => teardrop.enabled = word.is_on(),
            b"allow_two_segments" => teardrop.two_segments = word.is_on(),
            b"prefer_zone_connections" => teardrop.in_areas = !word.is_on(),
            b"best_length_ratio" => teardrop.length_ratio = first_number(word).unwrap_or(teardrop.length_ratio),
            b"max_length" => teardrop.max_length = first_length(word).unwrap_or(teardrop.max_length),
            b"best_width_ratio" => teardrop.width_ratio = first_number(word).unwrap_or(teardrop.width_ratio),
            b"max_width" => teardrop.max_width = first_length(word).unwrap_or(teardrop.max_width),
            b"curve_points" => teardrop.curved = first_number(word).is_some_and(|n| n > 0.0),
            b"curved_edges" => teardrop.curved = word.is_on(),
            b"filter_ratio" => teardrop.filter_ratio = first_number(word).unwrap_or(teardrop.filter_ratio),
            _ => {}
        }
    }
    teardrop
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tree;

    #[test]
    fn a_list_reads_as_kicad_writes_it() {
        let text = "(teardrops (best_length_ratio 0.6) (max_length 1.5) (best_width_ratio 0.8) (max_width 2) \
                    (curved_edges no) (filter_ratio 0.9) (enabled yes) (allow_two_segments yes) \
                    (prefer_zone_connections yes))";
        let tree = Tree::parse(text.as_bytes().to_vec()).unwrap();
        let read = read_teardrop(tree.root());
        let wanted = Teardrop {
            enabled: true,
            length_ratio: 0.6,
            max_length: 1_500_000,
            width_ratio: 0.8,
            ..Teardrop::default()
        };
        assert_eq!(read, wanted);
    }

    #[test]
    fn missing_words_are_off_as_kicad_takes_them() {
        let tree = Tree::parse(b"(teardrops (curve_points 5))".to_vec()).unwrap();
        let read = read_teardrop(tree.root());
        assert!(!read.enabled && !read.two_segments && read.in_areas && read.curved);
    }
}
