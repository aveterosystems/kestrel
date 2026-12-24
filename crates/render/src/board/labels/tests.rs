use super::{build::short, tracks::clip, writer::Taken};

#[test]
fn names_are_shortened_as_people_say_them() {
    assert_eq!(short("/power/VDD_3V3"), "VDD_3V3");
    assert_eq!(short("Net-(U1-A{slash}B)"), "Net-(U1-A/B)");
    assert_eq!(short("unconnected-(U5-Pad21)"), "NC");
}

#[test]
fn lines_are_clipped_to_the_picture() {
    assert_eq!(clip([-20.0, 0.0], [40.0, 0.0], [10.0, 10.0]), Some((0.25, 0.75)));
    assert_eq!(clip([-20.0, 11.0], [40.0, 0.0], [10.0, 10.0]), None);
}

#[test]
fn words_do_not_share_room() {
    let mut t = Taken::new([100.0, 100.0]);
    assert!(t.take([0.0, 0.0], [1.0, 0.0], 60.0, 10.0));
    assert!(!t.take([20.0, 5.0], [0.0, -1.0], 60.0, 10.0));
    assert!(t.take([0.0, 20.0], [1.0, 0.0], 60.0, 10.0));
    // Beyond the picture nothing is taken, and nothing breaks.
    assert!(t.take([1e6, 0.0], [1.0, 0.0], 60.0, 10.0));
}
