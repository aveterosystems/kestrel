//! Names that would meet by accident get a number.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use super::Graph;
use super::connection::Kind;
use super::subgraph::Rank;

impl Graph<'_> {
    pub(super) fn index_names(&mut self) {
        for (i, s) in self.subgraphs.iter().enumerate() {
            let connection = &s.connection;
            self.by_name.entry(connection.full.clone()).or_default().push(i);
            // Two vectors of one name and different lengths must not meet by accident either.
            if connection.kind == Kind::Vector {
                self.by_name.entry(prefix_only(&connection.full)).or_default().push(i);
            }
        }
    }

    /// Gives what only a pin names a name of its own.
    pub(super) fn number(&mut self, i: usize) {
        let s = &mut self.subgraphs[i];
        let label = s.driver.map_or("", |d| &s.drivers[d].name).to_owned();
        let connection = &mut s.connection;
        let count = |k: &str| self.by_name.get(k).map_or(0, Vec::len);
        let mut key = connection.full.clone();
        if count(&key) <= 1 && connection.kind == Kind::Vector {
            key = prefix_only(&key);
        }
        if count(&key) > 1 {
            for n in 1.. {
                if connection.kind == Kind::Group {
                    let label = numbered(&label, &connection.bus_prefix, n);
                    connection.set(&label, &self.aliases, 0);
                } else {
                    connection.suffix = format!("_{n}");
                    connection.renew();
                }
                if !self.by_name.contains_key(&connection.full) {
                    break;
                }
            }
            if let Some(all) = self.by_name.get_mut(&key) {
                all.retain(|&s| s != i);
            }
            self.by_name.insert(connection.full.clone(), vec![i]);
            self.subgraphs[i].numbered = true;
        }
        self.let_sheet_pin_join(i);
    }

    /// A sheet pin can meet other names on its sheet, unless something there already has its name
    /// without a path.
    fn let_sheet_pin_join(&mut self, i: usize) {
        let s = &self.subgraphs[i];
        let same = self.by_name.get(&s.connection.short);
        let taken = same.is_some_and(|all| all.iter().any(|&o| self.subgraphs[o].sheet == s.sheet));
        if s.rank() == Rank::SheetPin && !taken {
            self.subgraphs[i].strong = true;
        }
    }
}

/// The label of a bus in braces with a number before the brace. A bus without a name gets one, so
/// that two of them do not meet.
fn numbered(label: &str, prefix: &str, n: u32) -> String {
    let brace = label.find('{').filter(|_| prefix.is_empty()).unwrap_or(prefix.len());
    let prefix = if brace == 0 {
        "BUS"
    } else {
        label.get(..brace).unwrap_or("BUS")
    };
    format!("{prefix}_{n}{}", label.get(brace..).unwrap_or(""))
}

fn prefix_only(name: &str) -> String {
    format!("{}[]", name.split('[').next().unwrap_or(""))
}
