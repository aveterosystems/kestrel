//! What is shown of a thought that isn't opened: one line of it, and its last sentences while it goes on.

use super::words::Block;

/// So many letters of a thought are shown while it goes on, which is about four lines.
const MOST: usize = 170;

/// The last title in it, or the first sentence of the last paragraph that has a whole one, without its marks.
pub(super) fn headline(thought: &str) -> Option<String> {
    if let Some(title) = thought.split("\n\n").filter_map(title).last() {
        return Some(title.to_owned());
    }
    let all: Vec<String> = thought
        .split("\n\n")
        .map(|text| text.replace(['*', '`', '#'], ""))
        .collect();
    let sentence = |(at, paragraph): (usize, &String)| {
        let line = paragraph.trim();
        let is_whole = at + 1 < all.len() || line.ends_with('.');
        let end = line.find(". ").or(line.find('\n')).or(is_whole.then_some(line.len()))?;
        Some(line[..end].trim_end_matches('.').to_owned()).filter(|words| !words.is_empty())
    };
    all.iter().enumerate().rev().find_map(sentence)
}

/// The end of what is being thought, from the beginning of a sentence. Empty while there is no more than a title.
pub(super) fn latest(thought: &str) -> String {
    let all = thought.split("\n\n").filter(|text| title(text).is_none());
    let last = all.filter(|text| !text.trim().is_empty()).last().unwrap_or_default();
    let last = last.replace(['*', '`', '#'], "").replace('\n', " ");
    let mut rest = last.trim();
    while rest.chars().count() > MOST
        && let Some((_, after)) = rest.split_once(". ").filter(|(_, after)| !after.trim().is_empty())
    {
        rest = after;
    }
    rest.to_owned()
}

/// What there is to read under the line of a thought, which is its title already if it has no more than one.
pub(super) fn under_title(blocks: &[Block]) -> &[Block] {
    let is_title = |block: &Block| block.bold.first().is_some_and(|bold| *bold == (0..block.text.len()));
    match blocks {
        [first, rest @ ..] if is_title(first) && !rest.is_empty() && !rest.iter().any(is_title) => rest,
        all => all,
    }
}

/// The words of a paragraph that is nothing but a title.
fn title(text: &str) -> Option<&str> {
    let words = text.trim().strip_prefix("**")?.strip_suffix("**")?;
    (!words.is_empty() && !words.contains('*')).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::{super::words::Words, *};

    #[test]
    fn a_thought_is_told_by_its_title_or_a_whole_sentence() {
        let told = |text: &str| headline(text).unwrap_or_default();
        assert_eq!(
            told("**Checking the loop**\n\nIt is short. Now the"),
            "Checking the loop"
        );
        assert_eq!(told("**One**\n\nSo it is.\n\n**Two**\n\nAnd"), "Two");
        assert_eq!(told("**I look** at U3 first. Then"), "I look at U3 first");
        assert_eq!(told("It is hot.\n\nThe next"), "It is hot");
        assert_eq!(told("Half a sen"), "");
        assert_eq!(told("**Half a ti"), "");
    }

    #[test]
    fn a_title_that_the_line_shows_is_not_said_again() {
        let under = |text: &str| {
            let mut words = Words {
                text: text.to_owned(),
                ..Words::default()
            };
            words.read(|_, _| false, &[]);
            let shown = under_title(&words.blocks).iter();
            shown.map(|block| block.text.clone()).collect::<Vec<_>>()
        };
        assert_eq!(under("**One**\n\nSo it is."), ["So it is."]);
        assert_eq!(under("**One**"), ["One"], "there is nothing else to open");
        assert_eq!(under("**So** it is.\n\nYes."), ["So it is.", "Yes."]);
        // The line shows the last one, so the first is needed to tell them apart.
        assert_eq!(
            under("**One**\n\nIt is.\n\n**Two**\n\nNo."),
            ["One", "It is.", "Two", "No."]
        );
    }

    #[test]
    fn while_it_goes_on_its_last_sentences_are_shown() {
        assert_eq!(latest("**Checking the loop**"), "");
        assert_eq!(
            latest("**Checking the loop**\n\nIt is `short`.\nNow the"),
            "It is short. Now the"
        );
        assert_eq!(latest("One.\n\nTwo.\n\n"), "Two.");
        let long = format!("First. {}. Last of", "so ".repeat(80).trim());
        assert_eq!(latest(&long), "Last of");
        let single = "so ".repeat(80);
        assert_eq!(latest(&single), single.trim(), "there is no better place to begin");
    }
}
