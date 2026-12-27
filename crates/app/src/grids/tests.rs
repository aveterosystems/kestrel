use super::*;

#[test]
fn grids_are_listed_by_unit_with_the_users_own() {
    let mut grids = Grids::default();
    assert_eq!(grids.all(Unit::Mm), IN_MM);
    // The one in use is always there, whatever the unit.
    assert_eq!(grids.all(Unit::Mil).len(), IN_MIL.len() + 1);
    assert_eq!(grids.take(300_000), Ok(()));
    assert_eq!(grids.take(1_270_000), Ok(()));
    assert_eq!(grids.own, [300_000], "the others are in the list already");
    assert!(grids.all(Unit::Mm).contains(&300_000) && grids.all(Unit::Mil).contains(&300_000));
    assert!(grids.take(999).is_err() && grids.take(100 * MM + 1).is_err() && grids.take(-MM).is_err());
    assert_eq!(grids.step, 1_270_000);
    for step in 1..=7 {
        grids.take(step * 11_000).unwrap();
    }
    assert_eq!(grids.own, [77_000, 66_000, 55_000, 44_000, 33_000]);
}

#[test]
fn stepping_stays_at_the_ends() {
    let mut grids = Grids::default();
    let step = |grids: &mut Grids, unit, is_coarser| {
        grids.step = grids.next(unit, is_coarser);
        grids.step
    };
    assert_eq!(step(&mut grids, Unit::Mm, false), 50_000);
    // From one that is not in the list, to the next that is.
    assert_eq!(step(&mut grids, Unit::Mil, true), 50_800);
    assert_eq!(step(&mut grids, Unit::Mil, false), 25_400);
    assert_eq!(step(&mut grids, Unit::Mil, false), 25_400);
    grids.step = 2_540_000;
    assert_eq!(step(&mut grids, Unit::Mm, true), 2_540_000);
}

#[test]
fn a_grid_is_said_in_full() {
    let said = |step, unit| step_in_words(step, unit);
    assert_eq!(said(25_400., Unit::Mm), "0.0254");
    assert_eq!(said(25_400., Unit::Mil), "1");
    assert_eq!(said(MM as f64, Unit::Mm), "1");
    assert_eq!(said(100. * MM as f64, Unit::Mm), "100");
    assert_eq!(said(100_000., Unit::Mil), "3.9");
}

#[test]
fn a_file_with_no_good_grid_gives_the_usual_one() {
    let read = |text: &str| serde_json::from_str::<Grids>(text).unwrap().checked();
    assert_eq!(read(r#"{"step": 0, "own": [0, 5000, -3]}"#).own, [5_000]);
    assert_eq!(read(r#"{"step": 0}"#), Grids::default());
    assert_eq!(read(r#"{"measured_from": "drill"}"#).measured_from, MeasuredFrom::Drill);
}
