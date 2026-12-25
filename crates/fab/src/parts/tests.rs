//! Lists of made-up parts, worked out by hand.

use std::sync::Arc;

use ecad_model::{Board, Footprint, Property, Side};

use super::*;

/// A resistor of 0402 with these properties beside its reference and value.
pub(super) fn part(reference: &str, value: &str, own: &[(&str, &str)]) -> Footprint {
    let known = [("Reference", reference), ("Value", value)];
    let properties = known.iter().chain(own).map(|(name, value)| Property {
        name: (*name).into(),
        value: (*value).into(),
        text: None,
    });
    Footprint {
        library: "Resistor_SMD:R_0402".into(),
        properties: properties.collect(),
        ..Footprint::default()
    }
}

pub(super) fn not_fitted(mut part: Footprint) -> Footprint {
    part.flags.do_not_fit = true;
    part
}

pub(super) fn board(parts: impl IntoIterator<Item = Footprint>) -> Board {
    Board {
        footprints: Arc::new(parts.into_iter().map(Arc::new).collect()),
        ..Default::default()
    }
}

fn property(name: &str) -> Column {
    Column::Property(name.into())
}

fn choice(columns: impl Into<Vec<Column>>) -> ListChoice {
    ListChoice {
        columns: columns.into(),
        ..Default::default()
    }
}

/// The list as a file.
fn csv(board: &Board, choice: &ListChoice) -> String {
    let list = PartsList::new(board, choice, None);
    list.csv(&list.lines)
}

#[test]
fn parts_are_grouped_by_what_the_columns_show() {
    let board = board([
        part("R10", "10k", &[("MPN", "A")]),
        part("R2", "10k", &[("MPN", "B")]),
        not_fitted(part("R3", "10k", &[("MPN", "B")])),
    ]);
    assert_eq!(
        csv(&board, &ListChoice::default()),
        "References,Quantity,Value,Footprint,\"Do not fit\"\n\"R2, R10\",2,10k,R_0402,\nR3,1,10k,R_0402,DNF\n"
    );
    let mut own = choice([Column::References, property("MPN")]);
    assert_eq!(
        csv(&board, &own),
        "References,MPN,\"Do not fit\"\nR2,B,\nR3,B,DNF\nR10,A,\n"
    );
    own.not_fitted = false;
    assert_eq!(csv(&board, &own), "References,MPN\nR2,B\nR10,A\n");
}

#[test]
fn parts_that_nobody_buys_and_those_on_the_other_side_are_left_out() {
    let mut mark = part("FID1", "", &[]);
    mark.flags.not_in_bom = true;
    let mut logo = part("G1", "", &[]);
    logo.flags.board_only = true;
    let mut below = part("R2", "1k", &[]);
    below.side = Side::Bottom;
    let board = board([mark, logo, below, part("R1", "1k", &[]), part("", "", &[])]);
    let parts = |side| -> Vec<Vec<u32>> {
        let list = PartsList::new(&board, &ListChoice::default(), side);
        list.lines.into_iter().map(|line| line.parts).collect()
    };
    assert_eq!(parts(None), [[3, 2]]);
    assert_eq!(parts(Some(Side::Top)), [[3]]);
    assert_eq!(parts(Some(Side::Bottom)), [[2]]);
}

#[test]
fn a_column_finds_the_property_under_the_name_the_project_uses() {
    let board = board([
        part("R1", "1k", &[("Mfr. Part #", "A"), ("LCSC", "C1")]),
        part("R2", "1k", &[("Mfr. Part #", "A"), ("LCSC Part", "C1")]),
        part("R3", "1k", &[("Mfr. Part #", "A"), ("LCSC Part", "C1"), ("LCSC", "")]),
    ]);
    let asked = [
        Column::Quantity,
        property("MPN"),
        property("Mouser"),
        property("LCSC"),
        property("lcsc part #"),
    ];
    // Nobody wrote a number of Mouser, and both names of LCSC's are one column under the name used most.
    assert_eq!(
        csv(&board, &choice(asked)),
        "Quantity,\"Mfr. Part #\",\"LCSC Part\"\n3,A,C1\n"
    );
    let titles: Vec<String> = columns_of(&board).iter().map(|c| c.title().to_owned()).collect();
    let fixed = [
        "Quantity",
        "References",
        "Value",
        "Footprint",
        "Description",
        "Do not fit",
    ];
    assert_eq!(titles, [&fixed[..], &["LCSC Part", "Mfr. Part #"]].concat());
}

#[test]
fn names_that_disagree_on_a_part_stay_apart() {
    let board = board([
        part("R1", "1k", &[("MPN", "A"), ("Part Number", "HOUSE-1")]),
        part("R2", "1k", &[("MPN", "A"), ("Part Number", "HOUSE-2")]),
    ]);
    let asked = [
        Column::References,
        property("Manufacturer Part Number"),
        property("Part Number"),
    ];
    let file = "References,MPN,\"Part Number\"\nR1,A,HOUSE-1\nR2,A,HOUSE-2\n";
    assert_eq!(csv(&board, &choice(asked)), file);
}

#[test]
fn texts_with_variables_count_as_what_they_say() {
    let mut board = board([
        part("R1", "${LOAD}", &[("MPN", "${MAKER}-1"), ("Part Number", "RC-1")]),
        part("R2", "1k", &[("MPN", "RC-1")]),
        part("R3", "@{0.5 * 2}k", &[("Part Number", "${MAKER}-${VALUE}")]),
    ]);
    board.variables = Arc::new(
        [("LOAD", "1k"), ("MAKER", "RC")]
            .map(|(name, is)| (name.into(), is.into()))
            .into(),
    );
    let asked = [
        Column::References,
        Column::Value,
        property("MPN"),
        property("Part Number"),
    ];
    let file = "References,Value,MPN\n\"R1, R2\",1k,RC-1\nR3,1k,RC-1k\n";
    assert_eq!(csv(&board, &choice(asked)), file);
}

#[test]
fn a_property_with_the_name_of_a_fixed_column_is_not_that_column() {
    let board = board([part("R1", "1k", &[("Quantity", "per reel")])]);
    let both = choice([Column::Quantity, property("Quantity")]);
    assert_eq!(csv(&board, &both), "Quantity,Quantity\n1,\"per reel\"\n");
}

#[test]
fn values_sort_by_what_they_amount_to() {
    let board = board([
        part("R1", "10k", &[]),
        part("R2", "4k7", &[]),
        part("R3", "1M", &[]),
        part("C1", "100n", &[]),
        part("C2", "10u", &[]),
        part("U10", "LM358", &[]),
        part("U2", "LM358", &[]),
        part("U1", "LM78", &[]),
        part("R4", "4k7", &[]),
    ]);
    let sorted = |column, down| -> Vec<String> {
        let mut choice = choice([Column::References, Column::Quantity, Column::Value]);
        choice.sort = Some((column, down));
        let list = PartsList::new(&board, &choice, None);
        list.lines.into_iter().map(|line| line.references.join(" ")).collect()
    };
    let up = ["R2 R4", "R1", "R3", "C1", "C2", "U1", "U2 U10"];
    assert_eq!(sorted(Column::Value, false), up);
    assert_eq!(sorted(Column::Value, true), up.into_iter().rev().collect::<Vec<_>>());
    assert_eq!(sorted(Column::Quantity, true)[..3], ["R2 R4", "U2 U10", "C1"]);
    // A column that is not shown sorts nothing.
    assert_eq!(sorted(Column::Footprint, false)[0], "C1");
}

#[test]
fn what_the_schematic_says_describes_a_part() {
    let mut plain = part("R1", "1k", &[("Description", "")]);
    plain.description = Some("0402 land pattern".into());
    let mut own = part("R2", "1k", &[("Description", "Thin film")]);
    own.description = plain.description.clone();
    let file = csv(&board([plain, own]), &choice([Column::Description]));
    assert_eq!(file, "Description\n\"0402 land pattern\"\n\"Thin film\"\n");
}
