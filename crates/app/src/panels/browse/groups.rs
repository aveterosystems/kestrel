//! Parts and nets in groups that fold, and the rows that are left of them on screen. Nothing here knows of a window.

use crate::design::names::is_found;

/// What a group stands for, which is what choosing its name goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// A use of a sheet, by its place in the schematic.
    Sheet(usize),
    Parts,
    Nets,
}

/// A part or a net.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Entry {
    /// The number of the footprint or of the net.
    pub id: u32,
    /// Its name, without what the group says already.
    pub name: String,
    /// What it is, fainter after the name.
    pub about: String,
    /// The value of a part, at the end of the row.
    pub value: String,
    /// What else finds it: a net's whole name, or a value as it is written in the file.
    pub whole: String,
}

impl Entry {
    fn matches(&self, ask: &str) -> bool {
        let texts = [&self.name, &self.about, &self.value, &self.whole];
        texts.into_iter().any(|text| !text.is_empty() && is_found(text, ask))
    }
}

/// Many small parts of one kind, put away in a line of their own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub key: String,
    pub name: &'static str,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    /// What it is known by from one start to the next.
    pub key: String,
    pub name: String,
    /// What tells it from another of the same name.
    pub about: String,
    pub of: Of,
    pub entries: Vec<Entry>,
    pub lines: Vec<Line>,
    /// How many entries count as one: two for the halves of a pair.
    pub each: usize,
}

impl Group {
    pub(crate) fn new(key: impl Into<String>, name: impl Into<String>, of: Of, entries: Vec<Entry>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            about: String::new(),
            of,
            entries,
            lines: vec![],
            each: 1,
        }
    }

    fn all(&self) -> impl Iterator<Item = &Entry> {
        self.entries
            .iter()
            .chain(self.lines.iter().flat_map(|line| &line.entries))
    }

    /// The key of the line an entry is put away in, if it is in this group.
    pub(crate) fn line_of(&self, id: u32) -> Option<Option<&str>> {
        if self.entries.iter().any(|entry| entry.id == id) {
            return Some(None);
        }
        let line = self.lines.iter().find(|line| line.entries.iter().any(|e| e.id == id));
        line.map(|line| Some(&*line.key))
    }
}

/// One row on screen, by places in the list of groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    /// With how many it has that match.
    Group {
        at: usize,
        count: usize,
    },
    Line {
        at: usize,
        line: usize,
        count: usize,
    },
    Entry {
        at: usize,
        line: Option<usize>,
        entry: usize,
    },
}

/// The key of the nets that are left to route, which are in a group of their own as well.
pub(crate) const TO_ROUTE: &str = "to route";

/// How many of the groups match what was typed, in lower case.
pub(crate) fn matches(groups: &[Group], ask: &str) -> usize {
    let all = groups.iter().filter(|group| group.key != TO_ROUTE).flat_map(Group::all);
    all.filter(|entry| entry.matches(ask)).count()
}

/// The rows of the groups that are open. With something typed all are, and only what matches is left. A sheet is also
/// found by its name, whatever is on it.
pub(crate) fn rows(groups: &[Group], ask: &str, is_open: impl Fn(&str) -> bool) -> Vec<Row> {
    let kept = |entries: &[Entry]| -> Vec<usize> {
        let all = 0..entries.len();
        all.filter(|&n| ask.is_empty() || entries[n].matches(ask)).collect()
    };
    let open = |key: &str| !ask.is_empty() || is_open(key);
    let mut out = vec![];
    for (at, group) in groups.iter().enumerate() {
        let entries = kept(&group.entries);
        let lines: Vec<Vec<usize>> = group.lines.iter().map(|line| kept(&line.entries)).collect();
        let count = entries.len() + lines.iter().map(Vec::len).sum::<usize>();
        let is_named = matches!(group.of, Of::Sheet(_)) && is_found(&group.name, ask);
        if count == 0 && !ask.is_empty() && !is_named {
            continue;
        }
        out.push(Row::Group {
            at,
            count: count.div_ceil(group.each),
        });
        if !open(&group.key) {
            continue;
        }
        let entry = |line| move |entry| Row::Entry { at, line, entry };
        out.extend(entries.into_iter().map(entry(None)));
        for (line, entries) in lines.into_iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            let count = entries.len();
            out.push(Row::Line { at, line, count });
            if open(&group.lines[line].key) {
                out.extend(entries.into_iter().map(entry(Some(line))));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(names: &[&str]) -> Vec<Entry> {
        let one = |(id, name): (u32, &&str)| Entry {
            id,
            name: (*name).to_owned(),
            ..Default::default()
        };
        (0..).zip(names).map(one).collect()
    }

    fn sheets() -> Vec<Group> {
        let mut power = Group::new("/1", "Power", Of::Sheet(1), entries(&["U1", "R1"]));
        power.lines = vec![Line {
            key: "/1 C".into(),
            name: "Capacitors",
            entries: entries(&["C1", "C2", "C10"]),
        }];
        vec![power, Group::new("/2", "Empty", Of::Sheet(2), vec![])]
    }

    /// The rows as text: `+` for a group, `-` for a line.
    fn shown(groups: &[Group], ask: &str, open: &[&str]) -> Vec<String> {
        let one = |row: Row| match row {
            Row::Group { at, count } => format!("+{} {count}", groups[at].name),
            Row::Line { at, line, count } => format!("-{} {count}", groups[at].lines[line].name),
            Row::Entry { at, line: None, entry } => groups[at].entries[entry].name.clone(),
            Row::Entry {
                at,
                line: Some(line),
                entry,
            } => groups[at].lines[line].entries[entry].name.clone(),
        };
        rows(groups, ask, |key| open.contains(&key))
            .into_iter()
            .map(one)
            .collect()
    }

    #[test]
    fn only_what_is_open_has_rows_and_an_empty_sheet_stays() {
        let all = sheets();
        assert_eq!(shown(&all, "", &[]), ["+Power 5", "+Empty 0"]);
        assert_eq!(
            shown(&all, "", &["/1"]),
            ["+Power 5", "U1", "R1", "-Capacitors 3", "+Empty 0"]
        );
        assert_eq!(shown(&all, "", &["/1", "/1 C"]).len(), 8);
        // A line stays shut with the group round it.
        assert_eq!(shown(&all, "", &["/1 C"]).len(), 2);
    }

    #[test]
    fn what_is_typed_opens_everything_and_leaves_what_matches() {
        let all = sheets();
        assert_eq!(shown(&all, "c1", &[]), ["+Power 2", "-Capacitors 2", "C1", "C10"]);
        assert_eq!(shown(&all, "emp", &[]), ["+Empty 0"]);
        assert!(shown(&all, "x", &["/1"]).is_empty());
        assert_eq!((matches(&all, "1"), matches(&all, "x")), (4, 0));
    }

    #[test]
    fn halves_count_as_one_pair_and_what_is_to_route_is_counted_once() {
        let mut pairs = Group::new("pairs", "Pairs", Of::Nets, entries(&["D+", "D-"]));
        pairs.each = 2;
        let all = vec![Group::new(TO_ROUTE, "To route", Of::Nets, entries(&["D+"])), pairs];
        assert_eq!(shown(&all, "", &[]), ["+To route 1", "+Pairs 1"]);
        assert_eq!(matches(&all, "d"), 2);
        assert_eq!(all[1].line_of(1), Some(None));
        assert_eq!(all[1].line_of(9), None);
        assert_eq!(sheets()[0].line_of(2), Some(Some("/1 C")));
    }
}
