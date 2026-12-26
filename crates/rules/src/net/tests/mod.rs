//! `writing`: settings as rules of the file; `asking`: what counts, what is refused and what the user is told.

mod asking;
mod writing;

use std::sync::Arc;

use ecad_model::*;

use super::*;
use crate::sample::*;

/// Rules for the sample board with this rule file.
fn rules(source: &str) -> Rules {
    rules_on(source, |_| {})
}

fn rules_on(source: &str, change: impl FnOnce(&mut Board)) -> Rules {
    let mut board = board();
    board.custom_rules = Some(source.into());
    change(&mut board);
    let rules = Rules::new(&board, &DesignSettings::default(), no_text);
    assert_eq!(rules.problems(), &[], "{source}");
    rules
}

fn at_least(min: f64) -> NetRange {
    NetRange {
        min: Some(mm(min)),
        ..NetRange::default()
    }
}

fn usual(usual: f64) -> NetRange {
    NetRange {
        usual: Some(mm(usual)),
        ..NetRange::default()
    }
}

/// The rules once a net has other settings.
fn changed(rules: &Rules, net: NetId, change: impl FnOnce(&mut NetRules)) -> Result<(Rules, Vec<String>), String> {
    let mut settings = rules.net_rules(net);
    change(&mut settings);
    let done = rules.change_nets(&[(net, settings.clone())])?;
    let after = rules.with(done.custom_rules.as_deref().unwrap_or(""), &done.net_routing);
    assert_eq!(after.problems(), &[], "{}", after.source());
    assert_eq!(after.net_rules(net), settings, "{}", after.source());
    Ok((after, done.notes))
}

fn refused(rules: &Rules, net: NetId, change: impl FnOnce(&mut NetRules)) -> String {
    changed(rules, net, change).map(|_| ()).unwrap_err()
}
