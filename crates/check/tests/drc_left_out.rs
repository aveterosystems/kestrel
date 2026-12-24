//! What a project asks for that nobody looks for yet, and tuning profiles that are not there.

mod sketch;

use ecad_check::drc::{Kind, left_out};
use ecad_model::TuningProfile;
use ecad_rules::Rules;
use sketch::*;

/// What is left out on a board with one via.
fn missing(severities: &str, inside_via: &str) -> Vec<Kind> {
    let via = via(1, (0.0, 0.0), 0.8, 0.3).replace("(net 1)", &format!("(net 1) {inside_via}"));
    let (board, settings) = Files::new("left-out", &via, "", severities, "[]").load();
    left_out(&Rules::new(&board, &settings, no_text))
}

#[test]
fn only_what_the_project_asks_for_is_left_out() {
    let drilled_back = "(backdrill (size 0.5) (layers \"B.Cu\" \"F.Cu\"))";
    assert_eq!(missing("", ""), []);
    assert_eq!(missing("", drilled_back), [Kind::PostMachinedLayer]);
    let ignored = "\"track_on_post_machined_layer\": \"ignore\"";
    assert_eq!(missing(ignored, drilled_back), []);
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
