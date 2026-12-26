//! A list of changes in a few words, for the message of a version.

use std::collections::BTreeMap;

use crate::difference::{Difference, How, Kind};

/// How many groups are named before the rest is only counted.
const NAMED: usize = 3;

/// Such as `C9: moved 0.4 mm`, or `2 parts changed, 1 area added`. Empty without any.
pub fn summary(all: &[Difference]) -> String {
    if let [one] = all {
        let what = if one.what.is_empty() { one.how.word() } else { &one.what };
        let mut letters = what.chars();
        let first = letters.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
        return format!("{}: {first}{}", one.name, letters.as_str());
    }
    let mut groups: BTreeMap<(Kind, How), usize> = BTreeMap::new();
    for one in all {
        *groups.entry((one.kind, one.how)).or_default() += 1;
    }
    let named = groups.iter().take(NAMED).map(|((kind, how), count)| {
        let (kind, how) = (kind.title().to_lowercase(), how.word().to_lowercase());
        let end = if *count == 1 { "" } else { "s" };
        format!("{count} {kind}{end} {how}")
    });
    let mut words: Vec<String> = named.collect();
    match groups.values().skip(NAMED).sum::<usize>() {
        0 => {}
        1 => words.push("1 more change".to_owned()),
        more => words.push(format!("{more} more changes")),
    }
    words.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Place;

    fn one(kind: Kind, how: How, what: &str) -> Difference {
        Difference {
            kind,
            how,
            name: "C9".into(),
            what: what.into(),
            place: Place::Net(String::new()),
        }
    }

    #[test]
    fn changes_are_counted_by_kind() {
        assert_eq!(summary(&[]), "");
        assert_eq!(
            summary(&[one(Kind::Part, How::Changed, "Moved 0.4 mm")]),
            "C9: moved 0.4 mm"
        );
        assert_eq!(summary(&[one(Kind::Part, How::Removed, "")]), "C9: removed");
        let mut many = vec![
            one(Kind::Track, How::Added, ""),
            one(Kind::Track, How::Added, ""),
            one(Kind::Part, How::Changed, "x"),
        ];
        assert_eq!(summary(&many), "1 part changed, 2 tracks added");
        many.extend([
            one(Kind::Via, How::Removed, ""),
            one(Kind::Area, How::Added, ""),
            one(Kind::Drawing, How::Added, ""),
        ]);
        let words = "1 part changed, 2 tracks added, 1 via removed, 2 more changes";
        assert_eq!(summary(&many), words);
    }
}
