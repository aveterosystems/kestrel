use std::sync::Arc;

use ecad_check::drc;
use ecad_connect::Connectivity;
use ecad_fab::{PartsList, Review};

use crate::{
    bom::{BomRows, BomSettings},
    checks::finding::{Amount, Finding, Findings, Kind, Place},
    design::{Design, connections::Connections, names::length},
    example,
    layout::TableTab,
    panels::tables::{
        columns::{LISTED, TABS, Table, Width},
        found::{Folding, Found, Show},
    },
    settings::Unit,
    workspace::tests::open,
};

fn table(design: &Design, tab: TableTab) -> Table<'_> {
    Table {
        design,
        connections: None,
        tab,
        bom: None,
        only: None,
        found: None,
        unit: Unit::Mm,
        from: ecad_model::Point::ZERO,
        changes: None,
        needs: None,
        unfinished: None,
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
    let set = BomSettings::default().now;
    let list = PartsList::new(&d.board, &set.choice(), None);
    let review = Review::new(&d.board, &list);
    let bom = BomRows {
        has_boxes: false,
        list: &list,
        review: &review,
        set: &set,
        only_doubts: true,
        only: None,
    };
    let changes = [ecad_compare::Difference {
        kind: ecad_compare::Kind::Part,
        how: ecad_compare::How::Changed,
        name: "R1".into(),
        what: "Value 10k to 4k7".into(),
        place: ecad_compare::Place::Net("GND".into()),
    }];
    for (tab, _) in TABS.into_iter().chain(LISTED) {
        for bom in [None, Some(bom)] {
            for unit in [Unit::Mm, Unit::Mil] {
                let t = Table {
                    bom,
                    unit,
                    changes: Some(&changes),
                    ..table(&d, tab)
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
fn only_nets_with_work_left_are_listed_when_asked_for() {
    let mut d = example::design();
    Arc::make_mut(&mut d.board.tracks).clear();
    let connections = Connections::new(Connectivity::new(&d.board), &d.board);
    let mut t = table(&d, TableTab::Nets);
    // Until it is known, no figure stands in for it.
    assert_eq!([5, 8].map(|column| t.cell(0, column).text), ["–", "–"]);
    t.only = Some(&[]);
    assert!(t.order(None, "").is_empty());

    t.connections = Some(&connections);
    let mut open = d.facts.net_list.clone();
    open.retain(|net| connections.missing_on(*net) > 0);
    open.sort_unstable();
    t.only = Some(&open);
    let missing: Vec<f64> = t
        .order(Some((8, true)), "")
        .iter()
        .map(|row| t.cell(*row as usize, 8).number.unwrap())
        .collect();
    assert_eq!(missing.len(), connections.open_nets());
    assert!(missing.windows(2).all(|two| two[0] >= two[1]) && missing.last() >= Some(&1.));
    assert_eq!(missing.iter().sum::<f64>(), connections.missing as f64);
    assert!(missing.len() < t.len());
}

#[test]
fn areas_have_no_teardrops_and_no_rule_areas_and_holes_are_counted_by_size() {
    let mut d = example::design();
    let zones = Arc::make_mut(&mut d.board.zones);
    zones.truncate(3);
    let count = zones.len();
    let mut teardrop = (*zones[0]).clone();
    let mut rule_area = teardrop.clone();
    teardrop.teardrop = true;
    rule_area.keepout = Some(Default::default());
    zones.extend([teardrop, rule_area].map(Arc::new));
    assert_eq!(table(&d, TableTab::Areas).order(None, "").len(), count);

    let t = table(&d, TableTab::Holes);
    let total: f64 = (0..t.len()).map(|row| t.cell(row, 4).number.unwrap()).sum();
    let vias: f64 = (0..t.len()).map(|row| t.cell(row, 2).number.unwrap()).sum();
    assert_eq!(vias, d.board.vias.len() as f64);
    assert!(total > vias && (0..t.len()).all(|row| t.cell(row, 1).text.ends_with("lated")));
}

#[test]
fn a_saved_table_quotes_what_needs_it() {
    let mut d = example::design();
    let first = d.facts.part_list[0];
    let part = Arc::make_mut(&mut Arc::make_mut(&mut d.board.footprints)[first]);
    let value = part.properties.iter_mut().find(|p| &*p.name == "Value").unwrap();
    value.value = "10k, \"1%\"".into();
    let t = table(&d, TableTab::Parts);
    let csv = t.csv(&t.order(None, "10k, "));
    assert!(csv.starts_with("Part,Value,Footprint,Sheet,Pads\r\n"));
    assert!(csv.contains(",\"10k, \"\"1%\"\"\","), "{csv}");
}

#[test]
#[ignore = "a timing, run with --release --nocapture"]
fn twenty_thousand_rows() {
    let d = example::big(20_000);
    for tab in [TableTab::Nets, TableTab::Tracks] {
        let t = table(&d, tab);
        for (what, sort, ask) in [("sort", Some((0, false)), ""), ("filter", None, "lane12")] {
            let start = std::time::Instant::now();
            let n = t.order(sort, ask).len();
            println!("{tab:?} {what}: {n} of {} rows in {:.1?}", t.len(), start.elapsed());
        }
    }
    let findings = Findings::new((0..20_000).map(finding).collect());
    let t = Table {
        found: Some(Found {
            findings: &findings,
            show: Show::All,
            by_kind: true,
        }),
        ..table(&d, TableTab::Drc)
    };
    for (what, sort, ask) in [
        ("group", None, ""),
        ("sort", Some((3, false)), ""),
        ("filter", None, "track 12"),
    ] {
        let start = std::time::Instant::now();
        let rows = t.order(sort, ask);
        let ordered = start.elapsed();
        let seen = Folding::default().seen(&rows, &findings, true).len();
        println!(
            "Findings {what}: {seen} rows in {ordered:.1?}, folded in {:.1?}",
            start.elapsed() - ordered
        );
    }
}

/// One of many made-up findings of four kinds.
fn finding(n: usize) -> Finding {
    let kind = [
        drc::Kind::SilkOverlap,
        drc::Kind::SilkOverMask,
        drc::Kind::Clearance,
        drc::Kind::Short,
    ][n % 4];
    Finding {
        kind: Kind::Board(kind),
        severity: kind.usual_severity(),
        text: kind.title().to_owned(),
        between: vec![format!("Track {n}"), "Track, GND".to_owned()],
        items: vec![],
        symbols: vec![],
        nets: vec![],
        place: Place::Board {
            at: ecad_model::Point::ZERO,
            layer: None,
        },
        found: Some(Amount::Length(n as i64 * 7919 % 100_000)),
        wanted: None,
        rule: None,
        accepted: None,
        on_sheet: None,
    }
}

#[test]
fn a_row_under_a_heading_says_only_what_the_heading_does_not() {
    let d = example::design();
    let title = drc::Kind::Clearance.title();
    let mut noted = finding(2);
    noted.text = format!("{title}: near the edge");
    let findings = Findings::new(vec![finding(6), noted]);
    let listed = |by_kind: bool, show: Show| Table {
        found: Some(Found {
            findings: &findings,
            show,
            by_kind,
        }),
        ..table(&d, TableTab::Drc)
    };
    for t in [
        listed(true, Show::All),
        listed(false, Show::Kind(Kind::Board(drc::Kind::Clearance))),
    ] {
        assert!(t.leaves_out(0) && !t.leaves_out(1));
        let mut rows: Vec<_> = (0..2).map(|row| t.cell(row, 1)).collect();
        rows.sort_by(|a, b| a.aside.cmp(&b.aside));
        assert_eq!([&*rows[0].aside, &*rows[1].aside], ["", "near the edge"]);
        assert!(
            rows.iter()
                .all(|cell| cell.mark.is_some() && cell.text.starts_with("Track "))
        );
        // The file has no headings, so each of its lines says it all.
        assert_eq!(t.csv(&t.order(None, "")).matches(title).count(), 2);
    }
    let alone = listed(false, Show::All);
    assert!(!alone.leaves_out(0) && alone.cell(0, 1).mark.is_none());
}

#[gpui::test]
fn the_controls_of_a_table_are_on_a_line_under_its_header_at_any_width(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    for wide in [1480., 900.] {
        cx.simulate_resize(gpui::size(gpui::px(wide), gpui::px(872.)));
        view.update_in(cx, |this, window, cx| this.run("bom", window, cx));
        cx.run_until_parked();
        let head = cx.debug_bounds("close tables").expect("the header shows");
        let columns = cx.debug_bounds("columns").expect("the columns can be chosen");
        assert!(columns.top() > head.bottom(), "{wide}");
        assert!(columns.size.width > gpui::px(70.), "its name is cut off at {wide}");
    }
}

#[test]
fn every_title_fits_its_column_at_the_narrowest() {
    let design = example::design();
    for (tab, _) in TABS.into_iter().chain(LISTED).chain([(TableTab::Erc, "")]) {
        let table = table(&design, tab);
        let inside = super::view::narrowest(&table) - 12.;
        for column in table.columns().iter() {
            if let Width::Share(share) = column.width {
                // About 6.5 pixels a letter at the size of the titles, and 8 at each side.
                let needs = column.title.len() as f32 * 6.5 + 16.;
                assert!(inside * share / 100. >= needs, "{} in {tab:?}", column.title);
            }
        }
    }
}

#[test]
fn a_part_not_fitted_is_greyed_along_its_whole_row() {
    let mut d = example::design();
    for part in Arc::make_mut(&mut d.board.footprints) {
        Arc::make_mut(part).flags.do_not_fit = true;
    }
    let t = table(&d, TableTab::Parts);
    let tones: Vec<_> = (0..t.columns().len()).map(|c| t.cell(0, c).tone).collect();
    assert!(tones.iter().all(|tone| *tone == super::cells::Tone::Muted), "{tones:?}");
    assert_eq!(t.cell(0, 2).tag, Some("Not fitted"));
}
