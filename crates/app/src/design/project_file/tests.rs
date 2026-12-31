//! The project's own file, written and read again.

use std::sync::Arc;

use super::*;

struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let name = format!("ecad-project-{name}-{}.{PROJECT_ENDING}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    fn with(self, text: &str) -> Self {
        fs::write(&self.0, text).unwrap();
        self
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn span(from: u8, to: u8, is_micro: bool) -> ViaSpan {
    ViaSpan {
        layers: (LayerId(from), LayerId(to)),
        is_micro,
    }
}

fn board(spans: Vec<ViaSpan>) -> Board {
    Board {
        spans: spans.into(),
        ..crate::example::design().board
    }
}

#[test]
fn spans_come_back_and_the_rest_of_the_file_stays() {
    let file = File::new("rest").with(r#"{"version": 1, "review": {"by": "sam"}}"#);
    let with = board(vec![span(0, 7, false), span(0, 1, true)]);
    write_whole(&text(&with, &file.0).unwrap().unwrap(), &file.0).unwrap();
    let mut read = board(vec![]);
    assert_eq!(read_into(&mut read, &file.0), Ok(()));
    assert_eq!(read.spans, with.spans);
    assert_eq!(text(&read, &file.0), Ok(None), "nothing is new");
    read.spans = Arc::default();
    let without = String::from_utf8(text(&read, &file.0).unwrap().unwrap()).unwrap();
    assert!(without.contains("sam") && !without.contains(SPANS), "{without}");
}

#[test]
fn a_part_is_changed_and_the_rest_stays() {
    let file = File::new("part").with(r#"{"version": 1, "via_spans": [{"from": "F.Cu", "to": "B.Cu"}]}"#);
    change_part(&file.0, "sets", |all| {
        all.insert("fab".into(), 3.into());
    })
    .unwrap();
    assert_eq!(part(&file.0, "sets").unwrap().unwrap()["fab"], 3);
    change_part(&file.0, "sets", |all| {
        all.remove("fab");
    })
    .unwrap();
    assert_eq!(part(&file.0, "sets"), Ok(None));
    assert!(fs::read_to_string(&file.0).unwrap().contains("via_spans"));
    let newer = File::new("newer").with(r#"{"version": 2}"#);
    assert!(
        change_part(&newer.0, "sets", |_| {}).is_err(),
        "a newer file is never written over"
    );
}

#[test]
fn signal_checks_come_back_in_units_people_type_and_the_rest_stays() {
    let file = File::new("checks").with(r#"{"version": 1, "review": {"by": "sam"}}"#);
    let mut with = board(vec![]);
    with.signal_checks = Arc::new(SignalChecks {
        crosstalk: true,
        classes: vec!["HighSpeed".into()],
        return_distance: 2_540_000,
        ..SignalChecks::default()
    });
    let written = text(&with, &file.0).unwrap().unwrap();
    let words = String::from_utf8(written.clone()).unwrap();
    assert!(
        words.contains("\"return_distance_mm\": 2.54") && words.contains("sam"),
        "{words}"
    );
    write_whole(&written, &file.0).unwrap();
    let mut read = board(vec![]);
    assert_eq!(read_into(&mut read, &file.0), Ok(()));
    assert_eq!(read.signal_checks, with.signal_checks);
    assert_eq!(text(&read, &file.0), Ok(None), "nothing is new");
    read.signal_checks = Arc::default();
    let without = String::from_utf8(text(&read, &file.0).unwrap().unwrap()).unwrap();
    assert!(!without.contains(CHECKS) && without.contains("sam"), "{without}");
}

#[test]
fn signal_checks_that_cannot_be_are_told_of_left_off_and_kept_in_the_file() {
    let wrong = r#"{"version": 1, "signal_checks": {"crosstalk": true, "crosstalk_limit_percent": 90}}"#;
    let file = File::new("wrong checks").with(wrong);
    let mut read = board(vec![]);
    assert!(read_into(&mut read, &file.0).unwrap_err().contains("50 %"));
    assert_eq!(*read.signal_checks, SignalChecks::default());
    assert_eq!(text(&read, &file.0), Ok(None));
}

#[test]
fn via_rules_come_back_and_go_when_they_are_kicads() {
    let file = File::new("rules");
    let mut with = board(vec![]);
    Arc::make_mut(&mut with.via_rules).in_pad = ecad_model::ViaInPad::Refused;
    write_whole(&text(&with, &file.0).unwrap().unwrap(), &file.0).unwrap();
    let mut read = board(vec![]);
    assert_eq!(read_into(&mut read, &file.0), Ok(()));
    assert_eq!(read.via_rules, with.via_rules);
    let without = String::from_utf8(text(&board(vec![]), &file.0).unwrap().unwrap()).unwrap();
    assert!(!without.contains(via_rules::KEY), "{without}");
}

#[test]
fn copper_roughness_comes_back_by_layer_and_goes_when_unknown() {
    let file = File::new("roughness").with(r#"{"version": 1, "review": {"by": "sam"}}"#);
    let mut with = board(vec![]);
    let copper = with
        .stackup
        .iter()
        .position(|s| matches!(s.kind, ecad_model::StackKind::Copper(_)))
        .unwrap();
    let name = with.stackup[copper].name.clone();
    Arc::make_mut(&mut with.stackup)[copper].roughness = Roughness {
        bonded: Some(3_048),
        other: None,
    };
    let written = text(&with, &file.0).unwrap().unwrap();
    let words = String::from_utf8(written.clone()).unwrap();
    assert!(
        words.contains("\"bonded_rz_um\": 3.048") && !words.contains("other_rz_um"),
        "{words}"
    );
    write_whole(&written, &file.0).unwrap();
    let mut read = board(vec![]);
    assert_eq!(read_into(&mut read, &file.0), Ok(()));
    assert_eq!(read.stackup, with.stackup);
    assert_eq!(text(&read, &file.0), Ok(None), "nothing is new");
    let without = String::from_utf8(text(&board(vec![]), &file.0).unwrap().unwrap()).unwrap();
    assert!(
        !without.contains(roughness::KEY) && without.contains("sam"),
        "{without}"
    );
    // Copper that can't be that rough, and a layer the board doesn't have, are told of and taken as smooth.
    let wrong = format!(r#"{{"version": 1, "copper_roughness": {{"{name}": {{"other_rz_um": 31}}, "X.Cu": {{}}}}}}"#);
    let file = File::new("wrong roughness").with(&wrong);
    let mut read = board(vec![]);
    let told = read_into(&mut read, &file.0).unwrap_err();
    assert!(
        told.contains(&*name) && told.contains("X.Cu") && told.contains("smooth"),
        "{told}"
    );
    assert_eq!(read.stackup, board(vec![]).stackup);
}

#[test]
fn a_project_without_spans_gets_no_file() {
    assert_eq!(text(&board(vec![]), &File::new("none").0), Ok(None));
}

#[test]
fn a_file_that_is_not_understood_is_never_written_over() {
    for bad in [r#"{"version": 2}"#, "{", r#"{"via_spans": []}"#, "[]"] {
        let file = File::new("bad").with(bad);
        assert!(read_into(&mut board(vec![]), &file.0).is_err(), "{bad}");
        assert!(text(&board(vec![span(0, 7, false)]), &file.0).is_err(), "{bad}");
        assert_eq!(text(&board(vec![]), &file.0), Ok(None), "{bad}");
    }
}

#[test]
fn spans_of_layers_that_are_gone_are_told_of_and_stay_in_the_file() {
    let spans = r#"[{"from": "In1.Cu", "to": "F.Cu"}, {"from": "F.Cu", "to": "In40.Cu"}, 7]"#;
    let file = File::new("gone").with(&format!(r#"{{"version": 1, "via_spans": {spans}}}"#));
    let mut read = board(vec![]);
    assert!(read_into(&mut read, &file.0).is_err());
    assert_eq!(**read.spans, [span(0, 7, false), span(0, 1, false)]);
    assert_eq!(text(&read, &file.0), Ok(None));
}

#[test]
fn layout_needs_come_back_and_what_is_not_understood_stays() {
    use ecad_needs::{Ask, Corrections, Key, Kind, Need, Origin, Spot, Sure};
    // As written before there were needs in it.
    let older = r#"{"version": 1, "later": [1]}"#;
    let file = File::new("needs").with(older);
    let mut with = board(vec![]);
    let corrections = Corrections {
        wrong: vec![Key::Near(Spot::Part("/c5".into()))],
        needs: vec![Need {
            kind: Kind::Edge,
            ask: Ask::Edge { part: "/j1".into() },
            reason: "The case has its hole there.".into(),
            sure: Sure::Certain,
            origin: Origin::User,
        }],
    };
    with.layout_needs = corrections.text_for(&with).unwrap();
    write_whole(&text(&with, &file.0).unwrap().unwrap(), &file.0).unwrap();
    let mut read = board(vec![]);
    assert_eq!(read_into(&mut read, &file.0), Ok(()));
    assert_eq!(Corrections::on(&read), corrections);
    assert_eq!(text(&read, &file.0), Ok(None), "nothing is new");

    // One entry that no version so far knows leaves the others alone, and outlives them.
    let odd = r#""needs":[{"ask":"twisted"},"#;
    let odd = read.layout_needs.as_deref().unwrap().replace(r#""needs":["#, odd);
    let odd = File::new("odd-needs").with(&format!(r#"{{"version": 1, "layout_needs": {odd}}}"#));
    let told = read_into(&mut read, &odd.0);
    assert_eq!(told, Err("Skipped a layout need that couldn't be read.".into()));
    assert_eq!(Corrections::on(&read), corrections);
    read.layout_needs = Corrections::default().text_for(&read).unwrap();
    let left = String::from_utf8(text(&read, &odd.0).unwrap().unwrap()).unwrap();
    assert!(left.contains("twisted") && !left.contains("/j1"), "{left}");

    // Without any the file is as it was.
    let mut without = board(vec![]);
    let _ = read_into(&mut without, &file.0);
    without.layout_needs = None;
    let left = text(&without, &file.0).unwrap().unwrap();
    let json = |text: &[u8]| serde_json::from_slice::<Value>(text).unwrap();
    assert_eq!(json(&left), json(older.as_bytes()));
}
