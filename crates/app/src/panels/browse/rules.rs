//! Rules for the browser: every rule of the board by the name the checks give it, and what breaks each.

use crate::{
    checks::{Set, finding::Finding},
    workspace::Workspace,
};

impl Workspace {
    /// The board setup, each net class, the project's own rules, then any other the findings name.
    pub(super) fn every_rule(&self) -> Vec<String> {
        let mut names = vec!["Board setup".to_owned()];
        let classes = self.design.board.classes.iter();
        names.extend(classes.map(|class| format!("Net class '{}'", class.name)));
        if let Ok(settings) = &self.design.demands.board {
            let own = ecad_rules::rule_names(settings.custom_rules.as_deref().unwrap_or(""));
            names.extend(own.into_iter().map(|name| format!("Rule '{name}'")));
        }
        for (name, _) in self.board_findings().iter().filter_map(|f| f.rule.as_ref()) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }

    /// The places among the board's findings of those a rule is behind. `None` before the checks have run.
    pub(super) fn broken_by(&self, rule: &str) -> Option<Vec<usize>> {
        let findings = self.checks.of(Set::Board).findings.as_ref()?;
        let is_it = |f: &&Finding| f.rule.as_ref().is_some_and(|(name, _)| name == rule);
        Some(
            findings
                .all
                .iter()
                .enumerate()
                .filter(|(_, f)| is_it(f))
                .map(|(at, _)| at)
                .collect(),
        )
    }

    fn board_findings(&self) -> &[Finding] {
        self.checks.of(Set::Board).findings.as_ref().map_or(&[], |f| &f.all)
    }
}
