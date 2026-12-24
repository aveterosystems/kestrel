use super::*;

fn tree(text: &str) -> Tree {
    Tree::parse(text.into()).unwrap()
}

fn after(tree: &Tree) -> String {
    String::from_utf8(tree.to_bytes().into_owned()).unwrap()
}

const BOARD: &str = "(kicad_pcb\n\t(version 20241229)\n\t# keep (me\n\t(net 0 \"\")\n\t(segment\n\t\t(start 1 2)\n\t\t(width 0.2)\n\t)\n)\n";

#[test]
fn words_strings_comments_and_lists_are_told_apart() {
    let t = tree("(a b|c \"d \\\"(e\" f\"g #h\n  # (((\n(i) () )\n# end");
    let words: Vec<_> = t
        .root()
        .children()
        .map(|n| (n.is_list(), n.text().into_owned()))
        .collect();
    let want = [
        (false, "a"),
        (false, "b|c"),
        (false, "d \"(e"),
        (false, "f\"g"),
        (false, "#h"),
        (true, ""),
        (true, ""),
    ];
    assert_eq!(words, want.map(|(l, w)| (l, w.to_owned())));
    assert!(t.repairs().is_empty());
}

#[test]
fn escapes_follow_kicad() {
    let t = tree(r#"(a "\\n" "\n\x41g\101\q\xz")"#);
    assert_eq!(t.root().arg(0).unwrap().text(), "\\n");
    assert_eq!(t.root().arg(1).unwrap().text(), "\nAgA\\qxz");
}

#[test]
fn rule_files_hold_several_lists() {
    let t = tree("(version 1)\n(rule \"a b\")\n");
    assert_eq!((t.top().count(), t.version()), (2, 1));
}

/// Damaged text, the same put right, and the repairs with their lines.
type Case = (&'static str, &'static str, &'static [(usize, RepairKind)]);

#[test]
fn damage_is_put_right_and_reported() {
    let cases: &[Case] = &[
        (
            "(a\n (b no)c 0.9)\n)",
            "(a\n (b no)(c 0.9)\n)",
            &[(2, RepairKind::AddedOpening)],
        ),
        ("(a (b 1)", "(a (b 1))", &[(1, RepairKind::AddedClosing)]),
        ("(a\n (b 1)))\n", "(a\n (b 1)))\n", &[(2, RepairKind::IgnoredEnd)]),
        (
            "(a (b 1))\n (c 2))",
            "(a (b 1)\n (c 2))",
            &[(1, RepairKind::RemovedClosing)],
        ),
        ("(a \"b\n (c 1))", "(a \"b\"\n (c 1))", &[(1, RepairKind::ClosedText)]),
        (
            "(a \"b\\\r\n (c 1))",
            "(a \"b\\\\\"\r\n (c 1))",
            &[(1, RepairKind::ClosedText)],
        ),
        (
            "(kicad_pcb\n (net 1)\n (footprint\n  (pad 1\n )\n (segment\n  (width 1)\n )\n)",
            "(kicad_pcb\n (net 1)\n (footprint\n  (pad 1\n ))\n (segment\n  (width 1)\n )\n)",
            &[(6, RepairKind::AddedClosing)],
        ),
    ];
    for (found, fixed, repairs) in cases {
        let t = tree(found);
        assert_eq!(String::from_utf8_lossy(&t.text), *fixed);
        let got: Vec<_> = t.repairs().iter().map(|r| (r.line, r.kind)).collect();
        assert_eq!(&got, repairs, "{found}");
        assert_eq!(after(&t), *found, "an unedited file comes back as it was");
    }
    assert_eq!(tree("# only a comment\n").root().head(), b"");
    for hopeless in ["PCBNEW-BOARD Version 1", ")", "\"", "((", "a (b)"] {
        assert!(
            matches!(Tree::parse(hopeless.into()), Err(Error::Damaged { .. })),
            "{hopeless}"
        );
    }
}

#[test]
fn an_edit_changes_only_its_own_bytes() {
    let mut t = tree(BOARD);
    let segment = t.root().get("segment").unwrap();
    let (id, start, width) = (
        segment.id(),
        segment.get("start").unwrap().id(),
        segment.get("width").unwrap().id(),
    );
    t.replace(width + 2, "0.35").unwrap();
    t.insert(id, None, "(net 1)").unwrap();
    t.insert(start, None, "3").unwrap();
    t.insert(t.root().id(), None, "(gr_line (start 0 0) (stroke (width 1)))")
        .unwrap();
    let want = BOARD
        .replace("0.2)", "0.35)\n\t\t(net 1)")
        .replace("1 2)", "1 2 3)")
        .replace(
            "\t)\n)",
            "\t)\n\t(gr_line\n\t\t(start 0 0)\n\t\t(stroke\n\t\t\t(width 1)\n\t\t)\n\t)\n)",
        );
    assert_eq!(after(&t), want);
    t.remove(id).unwrap();
    assert!(matches!(t.replace(width + 2, "1"), Err(Error::Edit(_))));
    assert!(matches!(t.insert(id, None, "1"), Err(Error::Edit(_))));
    assert!(!after(&t).contains("segment") && after(&t).contains("gr_line"));
}

#[test]
fn a_comment_does_not_swallow_what_follows_a_removal() {
    let mut t = tree(BOARD);
    t.remove(t.root().get("net").unwrap().id()).unwrap();
    assert_eq!(after(&t), BOARD.replace("\t(net 0 \"\")\n", "\n"));
    Tree::parse(after(&t).into()).unwrap();
}

#[test]
fn inserted_text_follows_the_layout_around_it() {
    let mut one_line = tree("(kicad_pcb\n\t(layer \"F.Cu\")\n)");
    let layer = one_line.root().get("layer").unwrap().id();
    one_line.insert(layer, None, "(hide yes)").unwrap();
    assert_eq!(
        after(&one_line),
        "(kicad_pcb\n\t(layer \"F.Cu\"\n\t\t(hide yes)\n\t)\n)"
    );
    // The areas of teardrops in files of KiCad 9 are less indented than the lists round them.
    let mut flat = tree("(kicad_pcb\n(zone\n\t(net 1)\n)\n)");
    let zone = flat.root().get("zone").unwrap().id();
    flat.insert(zone, None, "(fill (a b))").unwrap();
    assert_eq!(
        after(&flat),
        "(kicad_pcb\n(zone\n\t(net 1)\n\t(fill\n\t\t(a b)\n\t)\n)\n)"
    );
    let mut old = tree("(module a\r\n  (at 1 2)\r\n  (pad 1 (at 0 0))\r\n)");
    let (root, pad) = (old.root().id(), old.root().get("pad").unwrap().id());
    old.insert(pad, None, "(size 1 1)").unwrap();
    old.insert(root, None, "(tags (b))").unwrap();
    assert_eq!(
        after(&old),
        "(module a\r\n  (at 1 2)\r\n  (pad 1 (at 0 0) (size 1 1))\r\n  (tags (b))\r\n)"
    );
}

#[test]
fn text_that_would_break_the_file_is_refused() {
    let mut t = tree(BOARD);
    for bad in ["", "(a", "a)", "a b", "\"a", "(a) (b)", "# a", ")(", " a"] {
        assert!(matches!(t.replace(1, bad), Err(Error::Edit(_))), "{bad}");
    }
    assert!(t.edits.is_empty());
}

#[test]
fn very_deep_nesting_is_read() {
    let deep = "(a".repeat(300_000) + &")".repeat(300_000);
    assert_eq!(tree(&deep).root().span().len(), deep.len());
    assert_eq!(tree(&"(a".repeat(300_000)).repairs().len(), 300_000);
}
