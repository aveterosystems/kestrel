//! Taking pieces out of the text of the rule file and putting others in, with all else as it was.

use std::ops::Range;

/// How the lines of the file end.
pub(super) fn line_end(source: &str) -> &'static str {
    if source.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Takes a piece out, with the line it leaves empty. Says where it was.
pub(super) fn cut(source: &mut String, at: Range<usize>) -> usize {
    let start = source[..at.start].trim_end_matches([' ', '\t']).len();
    let is_line_start = start == 0 || source[..start].ends_with('\n');
    let end = match source[at.end..].find('\n') {
        Some(end) if is_line_start && source[at.end..at.end + end].trim().is_empty() => at.end + end + 1,
        None if is_line_start && source[at.end..].trim().is_empty() => source.len(),
        _ => at.end,
    };
    source.replace_range(start..end, "");
    start
}

/// Takes a whole rule out, with one of the empty lines around it.
pub(super) fn cut_rule(source: &mut String, at: Range<usize>) {
    let place = cut(source, at);
    let end = line_end(source);
    let rest = &source[place..];
    if source[..place].ends_with(&end.repeat(2)) && (rest.is_empty() || rest.starts_with(end)) {
        source.replace_range(place - end.len()..place, "");
    }
}

/// Puts a rule in after what ends at `after`, with an empty line between if what follows there has one.
pub(super) fn add_rule(source: &mut String, after: usize, rule: &str) {
    let end = line_end(source);
    let rest = &source[after..];
    let gap = match rest.trim().is_empty() || rest.starts_with(&end.repeat(2)) {
        true => end.repeat(2),
        false => end.to_owned(),
    };
    let mut text = format!("{gap}{}", rule.replace('\n', end));
    if rest.is_empty() {
        text.push_str(end);
    }
    source.insert_str(after, &text);
}

/// Puts another part into a rule after one of its parts, set in like that one.
pub(super) fn add_part(source: &mut String, after: Range<usize>, part: &str) {
    let line = source[..after.start].rfind('\n').map_or(0, |line| line + 1);
    let indent = &source[line..after.start];
    let gap = match indent.trim().is_empty() && line > 0 {
        true => format!("{}{indent}", line_end(source)),
        false => " ".to_owned(),
    };
    source.insert_str(after.end, &format!("{gap}{part}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(source: &str, piece: &str) -> Range<usize> {
        let start = source.find(piece).unwrap();
        start..start + piece.len()
    }

    #[test]
    fn a_rule_that_is_added_and_taken_out_leaves_no_trace() {
        for source in [
            "(version 1)",
            "(version 1)\n",
            "(version 1)\n\n# next\n(rule b)\n",
            "(version 1)\n# next\n(rule b)\n",
            "(version 1)\r\n\r\n# next\r\n(rule b)\r\n",
        ] {
            let mut text = source.to_owned();
            add_rule(&mut text, "(version 1)".len(), "(rule a\n  (x))");
            assert!(text.starts_with("(version 1)") && text.contains("(rule a"), "{text}");
            assert_eq!(text.contains("\r\n"), source.contains("\r\n"));
            let rule = text.find("(rule a").unwrap()..text.find("(x))").unwrap() + 4;
            cut_rule(&mut text, rule);
            assert_eq!(text.trim_end(), source.trim_end());
        }
    }

    #[test]
    fn a_part_goes_with_its_line_but_not_with_a_comment() {
        let cut = |source: &str, piece: &str| {
            let mut text = source.to_owned();
            cut(&mut text, place(source, piece));
            text
        };
        assert_eq!(cut("(a\n  (b)\n  (c))", "(b)"), "(a\n  (c))");
        assert_eq!(cut("(a (b) (c))", "(b)"), "(a (c))");
        assert_eq!(cut("(a\n# why\n  (b))", "(b)"), "(a\n# why\n)");
    }

    #[test]
    fn a_new_part_stands_like_the_one_before() {
        let add = |source: &str| {
            let mut text = source.to_owned();
            add_part(&mut text, place(source, "(b)"), "(new)");
            text
        };
        assert_eq!(add("(a\n\t(b))"), "(a\n\t(b)\n\t(new))");
        assert_eq!(add("(a (b))"), "(a (b) (new))");
        assert_eq!(add("(a\n  (x) (b)\n)"), "(a\n  (x) (b) (new)\n)");
    }
}
