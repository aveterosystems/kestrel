use std::sync::Arc;

use super::*;
use crate::sample;

fn facts() -> Facts {
    let mut board = sample::board();
    Arc::make_mut(&mut board.variables).insert("GAP".into(), "0.3mm".into());
    Facts::new(&board, Arc::default(), sample::no_text, None)
}

#[test]
fn a_rule_has_all_its_parts() {
    let rules = read(
        r#"(version 1)
        # A comment with (brackets
        (rule "high voltage"
            (layer outer)
            (condition "A.NetClass == 'HV'")
            (severity warning)
            (constraint clearance (min "1.5mm + 0.5mm") (opt ${GAP}))
            (constraint disallow via track)
            (constraint zone_connection solid)
            (constraint min_resolved_spokes 3))
        (rule matched (constraint skew (within_diff_pairs) (max 5ps)))"#,
        &facts(),
    )
    .unwrap();
    let first = &rules[0];
    assert_eq!(
        (&*first.name, first.severity),
        ("high voltage", Some(Severity::Warning))
    );
    let outer = [sample::TOP, sample::BOTTOM].into_iter().collect();
    assert_eq!(first.layers, Some(outer));
    assert!(first.condition.is_some());
    let demands = &first.demands;
    assert_eq!(
        (demands[0].min, demands[0].opt, demands[0].max),
        (Some(2_000_000), Some(300_000), None)
    );
    assert!(demands[1].forbids.has(Kinds::MICRO_VIAS) && !demands[1].forbids.has(Kinds::PADS));
    assert_eq!((demands[2].join, demands[3].min), (PadJoin::Solid, Some(3)));
    let skew = &rules[1].demands[0];
    assert_eq!(
        (skew.within_pairs, skew.in_time, skew.max),
        (true, true, Some(5_000_000))
    );
}

#[test]
fn mistakes_have_their_line() {
    for (source, line, about) in [
        ("(rule x)", 1, "(version 1)"),
        ("(version 1)\n(rule x (constraint clearence (min 1mm)))", 2, "clearence"),
        ("(version 1)\n\n(rule x\n (condition \"A.Foo == 1\"))", 4, "Foo"),
        ("(version 1)\n(rule x (constraint clearance (min 0.2)))", 2, "unit"),
        ("(version 1)\n(rule x (constraint clearance (min 3ps)))", 2, "times"),
        ("(version 1)\n(rule x (layer \"F.Copper\"))", 2, "F.Copper"),
        ("(version 1)\n(rule x", 2, "missing closing bracket"),
        ("(version 1))", 1, "unmatched closing bracket"),
        ("(version 1)\n(rule \"x)", 2, "quote"),
    ] {
        let problems = read(source, &facts()).unwrap_err();
        assert_eq!(problems[0].line, line, "{source}: {problems:?}");
        assert!(problems[0].text.contains(about), "{source}: {problems:?}");
    }
    assert!(read("", &facts()).unwrap().is_empty());
}

#[test]
fn the_names_of_the_rules_come_in_file_order_and_a_broken_file_gives_none() {
    let source =
        "(version 1)\n(rule \"HV\" (constraint clearance (min 2mm)))\n(rule wide (constraint track_width (min 1mm)))";
    assert_eq!(super::rule_names(source), ["HV", "wide"]);
    assert!(super::rule_names("(version 1) (rule \"open\"").is_empty());
}
