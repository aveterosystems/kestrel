//! Finding things by typing a few of their letters.

/// How well `text` answers `ask`, or `None` when its letters are not all there in order.
/// Both must be lower case. Whole words and word starts beat letters scattered about.
pub fn score(text: &str, ask: &str) -> Option<i32> {
    let ask = ask.trim();
    if ask.is_empty() {
        return Some(0);
    }
    let long = text.chars().count() as i32;
    let start = |before: Option<char>| before.is_none_or(|c| !c.is_alphanumeric());
    if let Some(i) = text.find(ask) {
        let before = text[..i].chars().next_back();
        let place = if i == 0 {
            3000
        } else if start(before) {
            2000
        } else {
            1000
        };
        return Some(place - long);
    }
    // Several words may come in any order, so "track route" finds "Route a track".
    if ask.contains(' ') {
        let parts: Option<Vec<i32>> = ask.split_whitespace().map(|w| score(text, w)).collect();
        return parts?.into_iter().min().map(|s| s.min(900) - 10);
    }
    // At each letter, taking a word start when there is one ahead keeps "rdp" on
    // "Route a Differential Pair" rather than on its first loose match.
    let letters: Vec<char> = text.chars().collect();
    let (mut at, mut points, mut last) = (0, 0, None);
    for want in ask.chars() {
        let found = |from: usize, only_starts: bool| {
            (from..letters.len())
                .find(|&i| letters[i] == want && (!only_starts || start(i.checked_sub(1).map(|j| letters[j]))))
        };
        let next = last
            .filter(|&l: &usize| letters.get(l + 1) == Some(&want))
            .map(|l| l + 1);
        let word = found(at, true);
        let i = next.or(word).or_else(|| found(at, false))?;
        points += if next == Some(i) || word == Some(i) { 40 } else { 0 };
        last = Some(i);
        at = i + 1;
    }
    // Loose letters in a long line are noise.
    (points >= 40 * (ask.chars().count() as i32 - 1)).then_some(points - long)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best<'a>(all: &[&'a str], ask: &str) -> Option<&'a str> {
        let hit = |t: &&'a str| Some((score(&t.to_lowercase(), ask)?, *t));
        all.iter().filter_map(hit).max_by_key(|h| h.0).map(|h| h.1)
    }

    #[test]
    fn the_likely_command_comes_first() {
        let all: Vec<&str> = crate::commands::COMMANDS.iter().map(|c| c.title).collect();
        for (ask, want) in [
            ("route a t", "Route a track"),
            ("rdp", "Route a differential pair"),
            ("track route", "Route a track"),
            ("unit", "Switch units"),
            ("bom", "Bill of materials"),
            ("fit", "Fit to view"),
        ] {
            assert_eq!(best(&all, ask), Some(want), "{ask}");
        }
        assert_eq!(best(&all, "zzz"), None);
    }

    #[test]
    fn letters_must_be_in_order_and_names_can_hold_anything() {
        assert!(score("usb.vbus", "vbus") > score("usb.vbus", "bus"));
        assert_eq!(score("ab", "ba"), None);
        assert!(score("größe µ", "µ").is_some());
        assert_eq!(score("", "a"), None);
        assert_eq!(score("anything", "  "), Some(0));
    }
}
