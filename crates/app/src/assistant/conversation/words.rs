//! The words of an answer: its paragraphs and points, what is bold in them, and the names of parts and nets and the pages
//! of documents that can be clicked.

use std::ops::Range;

/// An answer as it was written, and what it comes to.
#[derive(Default)]
pub(in crate::assistant) struct Words {
    pub text: String,
    pub blocks: Vec<Block>,
}

/// A paragraph, or one point of a list.
#[derive(Debug, Default, PartialEq)]
pub(in crate::assistant) struct Block {
    /// What stands before a point: a dot, or its number. Nothing for a paragraph.
    pub mark: Option<String>,
    pub text: String,
    pub bold: Vec<Range<usize>>,
    pub names: Vec<Range<usize>>,
}

impl Words {
    /// Reads the text again. `is_name` says whether something is a part, a pin or a net, and is told whether it was
    /// marked as one. `sources` are the documents that can be named with a page.
    pub(super) fn read(&mut self, is_name: impl Fn(&str, bool) -> bool, sources: &[&str]) {
        self.blocks.clear();
        let mut is_open = false;
        for line in self.text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with("```") {
                is_open = false;
                continue;
            }
            let (mark, rest) = point(line);
            let title = rest.trim_start_matches('#');
            let is_title = title.len() < rest.len() && title.starts_with(' ');
            if mark.is_some() || is_title || !is_open || self.blocks.is_empty() {
                self.blocks.push(Block {
                    mark,
                    ..Default::default()
                });
            }
            is_open = !is_title;
            if let Some(block) = self.blocks.last_mut() {
                let start = block.text.len();
                block.add(if is_title { title.trim() } else { rest }, &is_name);
                if is_title {
                    block.bold.clear();
                    block.bold.push(start..block.text.len());
                }
            }
        }
        for block in &mut self.blocks {
            block.find_pages(sources);
        }
    }
}

/// Takes the mark of a point off a line.
fn point(line: &str) -> (Option<String>, &str) {
    for dash in ["- ", "* ", "• "] {
        if let Some(rest) = line.strip_prefix(dash) {
            return (Some("•".to_owned()), rest.trim_start());
        }
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    match line[digits..].strip_prefix(". ") {
        Some(rest) if (1..=2).contains(&digits) => (Some(line[..=digits].to_owned()), rest.trim_start()),
        _ => (None, line),
    }
}

impl Block {
    /// Adds a line, with its marks turned into places.
    fn add(&mut self, line: &str, is_name: &impl Fn(&str, bool) -> bool) {
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        let mut bold_from = None;
        let mut rest = line;
        while let Some(at) = rest.find(['*', '`']) {
            self.add_plain(&rest[..at], is_name);
            rest = &rest[at..];
            if let Some(after) = rest.strip_prefix("**") {
                match bold_from.take() {
                    Some(from) => self.bold.push(from..self.text.len()),
                    None => bold_from = Some(self.text.len()),
                }
                rest = after;
            } else if let Some((marked, after)) = rest.strip_prefix('`').and_then(|rest| rest.split_once('`')) {
                let from = self.text.len();
                self.text.push_str(marked);
                if is_name(marked, true) {
                    self.names.push(from..self.text.len());
                }
                rest = after;
            } else {
                // A mark that nothing closes, or one star, stands for itself.
                self.text.push_str(&rest[..1]);
                rest = &rest[1..];
            }
        }
        self.add_plain(rest, is_name);
        // The end of it is still to come.
        self.bold.extend(bold_from.map(|from| from..self.text.len()));
    }

    /// Finds where a page of a document is named, such as "TPS54202 datasheet, page 14".
    fn find_pages(&mut self, sources: &[&str]) {
        let mut pages: Vec<Range<usize>> = vec![];
        for source in sources.iter().filter(|source| !source.is_empty()) {
            for (from, _) in self.text.match_indices(source) {
                let end = from + source.len();
                let Some(number) = self.text[end..].strip_prefix(", page ") else {
                    continue;
                };
                let digits = number.len() - number.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let place = from..end + ", page ".len() + digits;
                // The name of one can end as that of another does, and then the longer is meant.
                pages.retain(|other| !(place.start <= other.start && other.end <= place.end));
                if digits > 0
                    && !pages
                        .iter()
                        .any(|other| other.start <= place.start && place.end <= other.end)
                {
                    pages.push(place);
                }
            }
        }
        // What is named within is part of it.
        self.names
            .retain(|name| !pages.iter().any(|page| page.start < name.end && name.start < page.end));
        self.names.extend(pages);
        self.names.sort_by_key(|name| name.start);
    }

    /// Adds words without marks, and finds the names among them.
    fn add_plain(&mut self, words: &str, is_name: &impl Fn(&str, bool) -> bool) {
        let start = self.text.len();
        self.text.push_str(words);
        let is_part = |c: char| c.is_alphanumeric() || "+-_.~{}".contains(c);
        let mut at = 0;
        for word in words.split(|c: char| !is_part(c)) {
            let name = word.trim_end_matches(['.', '-']);
            if !name.is_empty() && is_name(name, false) {
                self.names.push(start + at..start + at + name.len());
            }
            // Past the word and the letter that ended it.
            at += word.len();
            at += words[at..].chars().next().map_or(0, char::len_utf8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Words {
        let mut words = Words {
            text: text.to_owned(),
            ..Default::default()
        };
        let is_name = |name: &str, is_marked| ["U3", "U3.14"].contains(&name) || (is_marked && name == "GND");
        words.read(is_name, &["U3 datasheet", "TPS54202 datasheet", "a.pdf"]);
        words
    }

    fn cut<'a>(block: &'a Block, places: &[Range<usize>]) -> Vec<&'a str> {
        places.iter().map(|place| &block.text[place.clone()]).collect()
    }

    #[test]
    fn paragraphs_and_points() {
        let words = read("Two lines\nof one paragraph.\n\n- First\n  goes on\n- Second\n\n1. One\n12. Twelve\n\nEnd");
        let blocks: Vec<_> = words.blocks.iter().map(|b| (b.mark.as_deref(), &*b.text)).collect();
        let wanted = [
            (None, "Two lines of one paragraph."),
            (Some("•"), "First goes on"),
            (Some("•"), "Second"),
            (Some("1."), "One"),
            (Some("12."), "Twelve"),
            (None, "End"),
        ];
        assert_eq!(blocks, wanted);
        // A figure at the start of a line is no point.
        assert_eq!(read("3.3 V is low").blocks[0].text, "3.3 V is low");
    }

    #[test]
    fn names_can_be_clicked_and_marks_are_gone() {
        let words = read("**U3 is hot**: its pin U3.14 is on `GND`, not GND of µ U3. See U31 (U3/U3.14), `x`.");
        let block = &words.blocks[0];
        assert_eq!(
            block.text,
            "U3 is hot: its pin U3.14 is on GND, not GND of µ U3. See U31 (U3/U3.14), x."
        );
        assert_eq!(cut(block, &block.bold), ["U3 is hot"]);
        assert_eq!(cut(block, &block.names), ["U3", "U3.14", "GND", "U3", "U3", "U3.14"]);
    }

    #[test]
    fn a_page_of_a_document_can_be_clicked() {
        let text =
            "**5 V** (`TPS54202 datasheet, page 14`), U3 datasheet, page 2. See a.pdf, page x, U3, data.pdf, page 3.";
        let words = read(text);
        let block = &words.blocks[0];
        let wanted = [
            "TPS54202 datasheet, page 14",
            "U3 datasheet, page 2",
            "U3",
            "a.pdf, page 3",
        ];
        assert_eq!(cut(block, &block.names), wanted);
    }

    #[test]
    fn half_an_answer_reads_as_far_as_it_goes() {
        // It is read again with every word that comes in, wherever that ends.
        let all = "## Why\nThe **clearance** of `GND` is 2 * 3.\n- **U3** é";
        for end in (0..=all.len()).filter(|end| all.is_char_boundary(*end)) {
            read(&all[..end]);
        }
        let words = read("It is **bold");
        assert_eq!(cut(&words.blocks[0], &words.blocks[0].bold), ["bold"]);
        let title = &read(all).blocks[0];
        assert_eq!((&*title.text, cut(title, &title.bold)), ("Why", vec!["Why"]));
        assert_eq!(read("2 * 3 ` 4").blocks[0].text, "2 * 3 ` 4");
    }
}
