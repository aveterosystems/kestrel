//! What the board setup says of teardrops: `teardrop_options` and `teardrop_parameters` in the project file.

use ecad_model::{Teardrop, TeardropSetup};
use serde_json::Value;

use crate::format::clamp_mm;

pub(super) fn teardrop_setup(design: &Value) -> TeardropSetup {
    let mut setup = TeardropSetup::default();
    let flag = |entry: &Value, key: &str, value: &mut bool| {
        if let Some(on) = entry[key].as_bool() {
            *value = on;
        }
    };
    for options in design["teardrop_options"].as_array().into_iter().flatten() {
        flag(options, "td_onvia", &mut setup.vias);
        flag(options, "td_onpthpad", &mut setup.through_pads);
        flag(options, "td_onsmdpad", &mut setup.surface_pads);
        flag(options, "td_onroundshapesonly", &mut setup.round_only);
    }
    for entry in design["teardrop_parameters"].as_array().into_iter().flatten() {
        let target = match entry["td_target_name"].as_str() {
            Some("td_round_shape") => &mut setup.round,
            Some("td_rect_shape") => &mut setup.rect,
            _ => continue,
        };
        read_shape(entry, target);
    }
    setup
}

fn read_shape(entry: &Value, t: &mut Teardrop) {
    let ratio = |key: &str, value: &mut f64| *value = entry[key].as_f64().unwrap_or(*value);
    let length = |key: &str, value: &mut i64| *value = entry[key].as_f64().map(clamp_mm).unwrap_or(*value);
    let flag = |key: &str, value: &mut bool| *value = entry[key].as_bool().unwrap_or(*value);
    flag("td_enabled", &mut t.enabled);
    length("td_maxlen", &mut t.max_length);
    length("td_maxheight", &mut t.max_width);
    ratio("td_length_ratio", &mut t.length_ratio);
    ratio("td_height_ratio", &mut t.width_ratio);
    t.curved = entry["td_curve_segcount"].as_i64().map_or(t.curved, |n| n > 0);
    ratio("td_width_to_size_filter_ratio", &mut t.filter_ratio);
    flag("td_allow_use_two_tracks", &mut t.two_segments);
    flag("td_on_pad_in_zone", &mut t.in_areas);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_setup_gives_the_shapes_of_new_teardrops() {
        let design = serde_json::json!({
            "teardrop_options": [{"td_onvia": false, "td_onroundshapesonly": true}],
            "teardrop_parameters": [
                {"td_target_name": "td_round_shape", "td_maxlen": 1.5, "td_length_ratio": 0.4, "td_curve_segcount": 5},
                {"td_target_name": "td_rect_shape", "td_maxheight": 1.0, "td_on_pad_in_zone": true},
                {"td_target_name": "td_track_end", "td_maxlen": 9.0}
            ]
        });
        let setup = teardrop_setup(&design);
        assert!(!setup.vias && setup.round_only && setup.through_pads);
        assert_eq!((setup.round.max_length, setup.round.length_ratio), (1_500_000, 0.4));
        assert!(setup.round.curved && !setup.rect.curved);
        assert_eq!(setup.rect.max_width, 1_000_000);
        assert!(setup.rect.in_areas);
    }
}
