use super::*;

/// Each fault shows once: loose ends as work to route, and everything else as a finding.
#[gpui::test]
fn the_window_and_the_engine_count_the_same(cx: &mut TestAppContext) {
    let (view, cx) = shown("counting", true, cx);
    view.update(cx, |this, _| compare_with_engine(this, "faulty"));
}

fn compare_with_engine(this: &Workspace, name: &str) {
    let design = &this.design;
    let settings = design.demands.board.as_ref().unwrap();
    let rules = Rules::new(&design.board, settings, board::draw);
    let engine = drc::Checked::new(rules, &drc::Progress::default()).unwrap().findings();
    let to_route = engine.iter().filter(|f| f.kind == drc::Kind::Unconnected).count();
    let differences = parity::compare(
        &design.schematic,
        &design.nets,
        &design.board,
        parity::Match::References,
    );
    let severity = |kind: &drc::Kind| {
        let own = settings.severities.get(kind.key()).copied();
        own.unwrap_or(kind.usual_severity())
    };
    let kind = |d: &parity::Difference| drc::Kind::ALL.iter().find(|k| Some(k.key()) == d.change.key()).copied();
    let differ = differences
        .iter()
        .filter_map(kind)
        .filter(|k| severity(k) != Severity::Ignore)
        .count();
    let differ = if design.schematic.instances.is_empty() {
        0
    } else {
        differ
    };
    let window = found(this, Set::Board);
    assert_eq!(window.all.len(), engine.len() - to_route + differ, "{name}");
    let missing = this.connections.as_ref().unwrap().missing;
    // One finding for each pair of islands that is not joined, as the ratsnest has one line.
    println!("{name}: {to_route} findings of things that are not joined, {missing} lines to route");
    let sheet = this.checks.of(Set::Schematic).findings.clone().unwrap_or_default();
    println!(
        "{name}: engine {} on the board and {differ} differences; window {} errors, {} warnings, {} accepted; \
         schematic {} errors, {} warnings, {} accepted",
        engine.len(),
        window.errors,
        window.warnings,
        window.accepted,
        sheet.errors,
        sheet.warnings,
        sheet.accepted,
    );
}

/// The counts of the window against those of the engine, which is itself compared with KiCad in its own tests.
#[gpui::test]
#[ignore = "needs the corpus, run with --release --nocapture"]
fn real_boards_have_as_many_findings_as_the_engine_says(cx: &mut TestAppContext) {
    let home = std::env::var("HOME").unwrap_or_default();
    let corpus = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    let (view, cx) = open(faulty("corpus", false), cx);
    for name in [
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "video/video",
        "vme-wren/vme-wren",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
    ] {
        let file = PathBuf::from(format!("{corpus}/kicad/demos/{name}.kicad_pro"));
        let design = open_design(&file).unwrap();
        view.update(cx, |this, cx| this.set_design(design, None, cx));
        let begun = std::time::Instant::now();
        cx.run_until_parked();
        println!("{name}: found after {:.1?}", begun.elapsed());
        view.update(cx, |this, _| {
            compare_with_engine(this, name);
            let settings = this.design.demands.schematic.as_ref().unwrap();
            let (libraries, _) = crate::checks::schematic::libraries(&this.design);
            let engine = erc::check(&this.design.schematic, &this.design.nets, settings, libraries.as_ref());
            assert_eq!(found(this, Set::Schematic).all.len(), engine.len(), "{name}");
            println!(
                "  not checked: {:?} {:?}",
                this.not_checked(Set::Board),
                this.not_checked(Set::Schematic)
            );
        });
    }
}
