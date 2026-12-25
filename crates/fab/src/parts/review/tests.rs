use super::{
    super::tests::{board, not_fitted, part},
    *,
};
use crate::ListChoice;

/// What is said of each line, by its first reference.
fn doubts(parts: impl IntoIterator<Item = Footprint>) -> Vec<(String, String)> {
    let board = board(parts);
    let list = PartsList::new(&board, &ListChoice::default(), None);
    let review = Review::new(&board, &list);
    assert!(!review.has_no_numbers);
    let line = |(line, words): (&usize, &Vec<String>)| (list.lines[*line].references[0].clone(), words.join(" "));
    review.doubts.iter().map(line).collect()
}

fn said(of: &str, words: &str) -> (String, String) {
    (of.to_owned(), words.to_owned())
}

fn in_package(mut part: Footprint, package: &str) -> Footprint {
    part.library = format!("Mine:{package}").into();
    part
}

#[test]
fn parts_without_a_number_are_named() {
    let mut left_out = part("R9", "9k", &[]);
    left_out.flags.not_in_bom = true;
    let parts = [
        part("R1", "1k", &[("MPN", "A")]),
        part("R2", "1k", &[("MPN", "~")]),
        part("R3", "2k", &[("MPN", "TBD")]),
        // A number of a supplier will do.
        part("R4", "3k", &[("LCSC Part", "C25"), ("MPN", "")]),
        not_fitted(part("R5", "4k", &[])),
        left_out,
    ];
    assert_eq!(
        doubts(parts),
        [said("R1", "No part number for R2."), said("R3", "No part number.")]
    );
}

#[test]
fn a_design_without_numbers_is_told_once() {
    let board = board([
        part("R1", "1k", &[]),
        part("R2", "2k", &[("MPN", "-")]),
        part("R3", "1K", &[]),
    ]);
    let list = PartsList::new(&board, &ListChoice::default(), None);
    let review = Review::new(&board, &list);
    assert!(review.has_no_numbers);
    // Values written differently still count.
    let same = vec!["The same value is written as 1k and 1K.".to_owned()];
    assert_eq!(review.doubts, BTreeMap::from([(0, same.clone()), (2, same)]));
}

#[test]
fn one_number_on_different_parts() {
    let number = [("MPN", "RC-10K"), ("LCSC", "C1")];
    let parts = [
        part("R1", "10k", &number),
        part("R2", "22k", &number),
        in_package(part("R3", "10k", &number), "R_0603"),
        part("R6", "5k", &[("MPN", "C")]),
        in_package(part("R7", "5k", &[("MPN", "C")]), "R_0603"),
        part("J1", "USB1", &[("MPN", "D")]),
        part("J2", "USB2", &[("MPN", "D")]),
        // The same part in other words is not a different one.
        part("R4", "1k", &[("MPN", "B")]),
        part("R5", "1000", &[("MPN", "b")]),
    ];
    let written = "The same value is written as 1k and 1000.";
    let expected = [
        ("J1", "Same part number as USB2: D."),
        ("J2", "Same part number as USB1: D."),
        ("R1", "Same part number as 22k in R_0402 and 10k in R_0603: RC-10K."),
        ("R2", "Same part number as 10k in R_0402 and 10k in R_0603: RC-10K."),
        ("R3", "Same part number as 10k in R_0402 and 22k in R_0402: RC-10K."),
        ("R4", written),
        ("R5", written),
        ("R6", "Same part number as 5k in R_0603: C."),
        ("R7", "Same part number as 5k in R_0402: C."),
    ];
    assert_eq!(doubts(parts), expected.map(|(of, words)| said(of, words)));
}

#[test]
fn like_parts_with_different_numbers() {
    let parts = [
        part("R1", "10k", &[("MPN", "A")]),
        part("R2", "10K", &[("MPN", "B")]),
        part("R3", "10k", &[("LCSC", "C7")]),
        // Another footprint, another kind of part and another tolerance are other parts.
        in_package(part("R4", "10k", &[("MPN", "D")]), "R_0603"),
        part("RT1", "10k", &[("MPN", "E")]),
        part("R5", "10k 1%", &[("MPN", "F")]),
    ];
    let words = "10k in R_0402 has different part numbers: A and B.";
    assert_eq!(doubts(parts), [said("R1", words), said("R2", words)]);
}

#[test]
fn what_could_differ_is_never_called_the_same() {
    let numbered = |reference: &str, value: &str, number: &str| part(reference, value, &[("MPN", number)]);
    let parts = [
        numbered("R1", "1m", "A"),
        numbered("R2", "1M", "B"),
        numbered("U1", "lm358", "C"),
        numbered("U2", "LM358", "D"),
        numbered("C1", "104", "E"),
        numbered("C2", "100n", "F"),
    ];
    assert_eq!(doubts(parts), []);
}

#[test]
fn a_long_list_is_cut() {
    assert_eq!(listed(&["A"]), "A");
    assert_eq!(listed(&["A", "B", "C"]), "A, B and C");
    assert_eq!(listed(&["A", "B", "C", "D", "E"]), "A, B, C and 2 more");
}
