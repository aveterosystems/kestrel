use ecad_edit::{Command, Item};
use ecad_model::Point;

use super::*;

/// Each fault shows once: everything the engine and the comparison find, and nothing else.
#[gpui::test]
fn the_window_and_the_engine_count_the_same(cx: &mut TestAppContext) {
    let (view, cx) = shown("counting", true, cx);
    view.update(cx, |this, _| compare_with_engine(this, "faulty"));
}

pub(super) fn compare_with_engine(this: &Workspace, name: &str) {
    let design = &this.design;
    // With what the window has read of the libraries.
    let settings = this.checks.checked.as_ref().unwrap().rules().settings();
    let rules = Rules::new(&design.board, settings, strokes_of);
    let engine = drc::Checked::new(rules, &drc::Progress::default()).unwrap().findings();
    let differences = parity::compare(
        &design.schematic,
        &design.nets,
        &design.board,
        parity::Match::References,
    );
    let checks = design.check_settings();
    let severity = |kind: &drc::Kind| kind.severity_in(&checks);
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
    assert_eq!(window.all.len(), engine.len() + differ, "{name}");
    let missing = this.connections.as_ref().unwrap().missing;
    let sheet = this.checks.of(Set::Schematic).findings.clone().unwrap_or_default();
    println!(
        "{name}: {missing} lines to route; engine {} on the board and {differ} differences; window {} errors, {} warnings, {} accepted; \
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
        "royalblue54L_feather/RoyalBlue54L-Feather.kicad_pro",
        "video/video.kicad_pro",
        "vme-wren/vme-wren.kicad_pro",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_pro",
        "multichannel/multichannel_mixer-unrouted.kicad_pcb",
    ] {
        let file = PathBuf::from(format!("{corpus}/kicad/demos/{name}"));
        let design = open_design(&file).unwrap();
        view.update(cx, |this, cx| this.set_design(design, None, cx));
        let begun = std::time::Instant::now();
        cx.run_until_parked();
        println!("{name}: found after {:.1?}", begun.elapsed());
        view.update(cx, |this, cx| {
            compare_with_engine(this, name);
            // The part with the most pads goes elsewhere, so that much changes.
            let parts = this.design.board.footprints.iter().enumerate();
            let part = parts.filter(|(_, f)| !f.locked).max_by_key(|(_, f)| f.pads.len());
            if let Some((part, _)) = part {
                let items = vec![Item::Footprint(part as u32)];
                let by = Point::new(mm(1.), mm(0.5));
                this.edit(&Command::Move { items, by }, cx).unwrap();
            }
        });
        cx.run_until_parked();
        view.update(cx, |this, _| {
            compare_with_engine(this, &format!("{name} after an edit"));
            if this.design.schematic.instances.is_empty() {
                return;
            }
            let settings = this.design.demands.schematic.as_ref().unwrap();
            let (libraries, _) = crate::checks::schematic::libraries(&this.design);
            let project = crate::checks::schematic::simulation_project(&this.design);
            let engine = erc::check(
                &this.design.schematic,
                &this.design.nets,
                settings,
                libraries.as_ref(),
                project.as_ref(),
            );
            assert_eq!(found(this, Set::Schematic).all.len(), engine.len(), "{name}");
            println!(
                "  not checked: {:?} {:?}",
                this.not_checked(Set::Board),
                this.not_checked(Set::Schematic)
            );
        });
    }
}
