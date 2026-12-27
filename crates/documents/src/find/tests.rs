use super::*;

fn page(lines: &[&str]) -> Vec<Line> {
    let size = |text: &str| if text.starts_with('#') { 14.0 } else { 9.0 };
    lines
        .iter()
        .map(|text| Line {
            size: size(text),
            text: text.trim_start_matches('#').to_owned(),
        })
        .collect()
}

fn pages_for(pages: &[Vec<Line>], asked: &str) -> Vec<usize> {
    let pages: Vec<&[Line]> = pages.iter().map(Vec::as_slice).collect();
    find(&pages, &[], asked, 5).iter().map(|found| found.page).collect()
}

fn datasheet() -> Vec<Vec<Line>> {
    let entries = [
        "Absolute Maximum Ratings ........ 3",
        "Pin Functions ................... 2",
        "Input Capacitor ................. 4",
        "Layout Guidelines ............... 5",
        "Package ......................... 6",
    ];
    vec![
        page(&entries),
        page(&[
            "#Pin Functions",
            "VIN 1 Supply. Place the input capacitor close to it.",
            "GND 2 Ground",
        ]),
        page(&[
            "#Absolute Maximum Ratings",
            "VIN -0.3 20 V",
            "Stresses beyond the absolute maximum ratings do harm.",
        ]),
        page(&[
            "#Input Capacitor",
            "For most applications 10 μF is enough.",
            "The output needs 22 μF.",
        ]),
        page(&["#Layout Guidelines", "Put the capacitor at the input next to the pins."]),
        page(&[
            "#Package",
            "Revised: layout of the table of absolute maximum ratings.",
            "WSON 2 mm × 2 mm",
        ]),
    ]
}

#[test]
fn the_chapter_itself_comes_before_what_mentions_it() {
    let sheet = datasheet();
    assert_eq!(pages_for(&sheet, "absolute maximum ratings")[0], 3);
    assert_eq!(pages_for(&sheet, "Input capacitors")[0], 4);
    // It has another name here.
    assert_eq!(pages_for(&sheet, "recommended layout")[0], 5);
    assert_eq!(pages_for(&sheet, "pinout")[0], 2);
    assert!(
        !pages_for(&sheet, "absolute maximum ratings").contains(&1),
        "the list of chapters"
    );
    assert!(pages_for(&sheet, "zebra").is_empty() && pages_for(&sheet, " ?").is_empty());
}

#[test]
fn the_lines_around_are_shown() {
    let sheet = datasheet();
    let pages: Vec<&[Line]> = sheet.iter().map(Vec::as_slice).collect();
    let found = find(&pages, &[], "input capacitor", 1);
    assert_eq!(found.len(), 1);
    assert!(found[0].lines.plain().contains("10 μF is enough"));
}

#[test]
fn a_name_broken_over_two_lines_is_found() {
    let sheet = vec![
        page(&["Nothing here."]),
        page(&["The recommended value of the bootstrap", "capacitor is 100 nF."]),
    ];
    assert_eq!(pages_for(&sheet, "bootstrap capacitor"), [2]);
}

#[test]
fn endings_do_not_matter() {
    assert_eq!(words("Recommendations"), words("recommended"));
    assert_eq!(words("C_IN capacitors"), words("CIN capacitor"));
    assert_eq!(words("TPS62170"), ["tps62170"]);
}

#[test]
fn a_table_with_dots_is_no_list_of_chapters_and_the_history_comes_last() {
    let table = page(&[
        "Absolute Maximum Ratings",
        "Voltage on Any Pin ..... -0.3V to +6.0V",
        "Junction Temperature ..... +125°C",
        "Storage Temperature ..... -40°C to +85°C",
        "Lead Temperature ..... +260°C",
        "Soldering Temperature ..... +260°C",
    ]);
    let history = page(&["#Revision History (continued)", "#Absolute Maximum Ratings", "2, 9"]);
    assert_eq!(pages_for(&[history, table], "absolute maximum ratings"), [2, 1]);
}
