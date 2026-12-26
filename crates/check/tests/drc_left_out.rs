//! What a project asks for that nobody looks for yet, and tuning profiles that are not there.

mod sketch;

use ecad_check::drc::{Kind, left_out};
use ecad_model::TuningProfile;
use ecad_rules::Rules;
use sketch::*;

/// What is left out on a board with one net class that names a profile.
fn missing(severities: &str, has_widths: bool) -> Vec<Kind> {
    let (board, mut settings) = Files::new("left-out", &pad(1), "", severities, "[]").load();
    settings.tuning_profiles = vec![TuningProfile {
        class: "A".into(),
        name: "thin".into(),
        is_known: true,
        has_widths,
        layers: Vec::new(),
        via_delay: 0,
    }];
    left_out(&Rules::new(&board, &settings, no_text))
}

#[test]
fn only_what_the_project_asks_for_is_left_out() {
    let on = "\"tuning_profile_track_geometries\": \"error\"";
    assert_eq!(missing(on, false), []);
    assert_eq!(missing(on, true), [Kind::TuningProfileTracks]);
    let ignored = "\"tuning_profile_track_geometries\": \"ignore\"";
    assert_eq!(missing(ignored, true), []);
}

#[test]
fn a_tuning_profile_that_is_not_there_is_told() {
    let severities = "\"tuning_profile_track_geometries\": \"error\"";
    let (board, mut settings) = Files::new("profiles", &pad(1), "", severities, "[]").load();
    settings.tuning_profiles = [("A", "thin", true), ("B", "gone", false)]
        .map(|(class, name, is_known)| TuningProfile {
            class: class.into(),
            name: name.into(),
            is_known,
            has_widths: is_known,
            layers: Vec::new(),
            via_delay: 0,
        })
        .into();
    let checked = full(&board, &settings);
    let mut found = checked
        .findings()
        .into_iter()
        .filter(|f| f.kind == Kind::MissingTuningProfile);
    assert_eq!(found.next().unwrap().note.unwrap(), "B names gone".into());
    assert!(found.next().is_none());
    assert_eq!(left_out(checked.rules()), [Kind::TuningProfileTracks]);
}
