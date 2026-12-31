//! The nets that couple into a line, as the crosstalk check finds them, in the crosstalk of the line.

use std::sync::Arc;

use ecad_check::drc;
use ecad_model::SignalChecks;
use ecad_rules::ItemId;
use gpui::TestAppContext;

use crate::{
    checks::{Kind, Set},
    example,
    simulate::signals::Signal,
    workspace::tests::open,
};

#[gpui::test]
fn the_nets_that_couple_into_a_line_are_its_crosstalk_findings(cx: &mut TestAppContext) {
    let mut design = example::design();
    let classes = design.board.classes.iter().map(|class| class.name.clone()).collect();
    design.board.signal_checks = Arc::new(SignalChecks {
        crosstalk: true,
        classes,
        crosstalk_limit: 0.0,
        ..SignalChecks::default()
    });
    let (view, cx) = open(design, cx);
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let findings = w.checks.of(Set::Board).findings.clone().expect("the checks have run");
        let crosstalk = Kind::Board(drc::Kind::Crosstalk);
        let first = findings
            .all
            .iter()
            .find(|f| f.kind == crosstalk)
            .expect("crosstalk on the example");
        let net_of = |id: &ItemId| match id {
            ItemId::Track(i) => w.design.board.tracks[*i as usize].net,
            _ => panic!("crosstalk is between tracks"),
        };
        let signal = Signal::of(&w.design.board, net_of(&first.items[0]));
        let found = w.aggressors(signal);
        let all = findings.all.iter().filter(|f| f.kind == crosstalk);
        let into = all.filter(|f| signal.nets().any(|n| n == net_of(&f.items[0])));
        assert_eq!(found.len(), into.count());
        assert!(
            found.windows(2).all(|two| two[0].share >= two[1].share),
            "the strongest first"
        );
        for aggressor in &found {
            let finding = &findings.all[aggressor.at];
            assert_eq!(net_of(&finding.items[1]), aggressor.net);
        }
        w.choose_finding(Set::Board, found[0].at, cx);
        let (chosen, _) = w.chosen_finding().expect("chosen");
        assert_eq!(chosen.at, found[0].at);
    });
}
