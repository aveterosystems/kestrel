use crate::{
    design::{Design, names::length},
    example,
    layout::TableTab,
    panels::tables::columns::{TABS, Table},
    settings::Unit,
};

fn table(design: &Design, dock: TableTab) -> Table<'_> {
    Table {
        design,
        dock,
        grouped: false,
        unit: Unit::Mm,
    }
}

#[test]
fn sorting_is_by_value_and_turns_round() {
    let d = example::design();
    let t = table(&d, TableTab::Tracks);
    let up = t.order(Some((3, false)), "");
    let long = |r: &u32| length(&d.board.tracks[*r as usize]);
    assert_eq!(up.len(), d.board.tracks.len());
    assert!(up.windows(2).all(|w| long(&w[0]) <= long(&w[1])));
    let down = t.order(Some((3, true)), "");
    assert!(down.windows(2).all(|w| long(&w[0]) >= long(&w[1])));
    let parts = table(&d, TableTab::Parts);
    let names: Vec<_> = parts
        .order(Some((0, false)), "c1")
        .iter()
        .map(|r| parts.cell(*r as usize, 0).text)
        .collect();
    assert_eq!(names[..3], ["C1", "C10", "C11"]);
}

#[test]
fn a_filter_looks_in_every_column() {
    let d = example::design();
    let t = table(&d, TableTab::Parts);
    assert!(!t.order(None, "  QFN-48 ").is_empty());
    assert_eq!(t.order(None, "usb-c").len(), 1);
    assert!(t.order(None, "nothing like it").is_empty());
    assert_eq!(t.order(None, "").len(), t.len());
}

#[test]
fn every_cell_of_every_table_can_be_asked_for() {
    let d = example::design();
    for (dock, _) in TABS {
        for grouped in [false, true] {
            for unit in [Unit::Mm, Unit::Mil] {
                let t = Table {
                    design: &d,
                    dock,
                    grouped,
                    unit,
                };
                for r in 0..t.len() + 1 {
                    for c in 0..t.columns().len() + 1 {
                        t.cell(r, c);
                    }
                }
            }
        }
    }
}

#[test]
fn a_saved_table_quotes_what_needs_it() {
    let d = example::design();
    let t = Table {
        grouped: true,
        ..table(&d, TableTab::Parts)
    };
    let csv = t.csv(&t.order(None, "resistor"));
    assert!(csv.starts_with("Qty,Parts,Value,Footprint,Description\r\n"));
    assert!(csv.contains("\"Resistor, 1%\"\r\n"), "{csv}");
}

#[test]
#[ignore = "a timing, run with --release --nocapture"]
fn twenty_thousand_rows() {
    let d = example::big(20_000);
    for dock in [TableTab::Nets, TableTab::Tracks] {
        let t = table(&d, dock);
        for (what, sort, ask) in [("sort", Some((0, false)), ""), ("filter", None, "lane12")] {
            let start = std::time::Instant::now();
            let n = t.order(sort, ask).len();
            println!("{dock:?} {what}: {n} of {} rows in {:.1?}", t.len(), start.elapsed());
        }
    }
}
