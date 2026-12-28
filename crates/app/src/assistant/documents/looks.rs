//! Which drawing the sizes of a 3D model are from, to show it beside the model.

use ecad_documents::Part;

use super::{Documents, Source};

impl Documents {
    /// Remembers that a part of a page was looked at. Several views of one page are taken together.
    pub(in crate::assistant) fn note_look(&self, of: &str, page: usize, part: Part) {
        let mut inside = self.inside();
        let seen = inside.looks.entry((of.to_owned(), page)).or_insert(part);
        *seen = Part {
            left: seen.left.min(part.left),
            top: seen.top.min(part.top),
            right: seen.right.max(part.right),
            bottom: seen.bottom.max(part.bottom),
        };
    }

    /// The first page that a text names somewhere, with the part of it that was looked at. `None` for the part stands
    /// for all of the page.
    pub(crate) fn drawing_in(&self, text: &str) -> Option<(Source, usize, Option<Part>)> {
        let (source, page) = self.page_in(text)?;
        let seen = self.inside().looks.get(&(source.of.clone(), page)).copied();
        Some((source, page, seen))
    }

    /// The first page of one of the documents that a text names somewhere.
    fn page_in(&self, text: &str) -> Option<(Source, usize)> {
        let of = |source: Source| {
            let at = text.find(&format!("{}, page ", source.name))?;
            let after = &text[at + source.name.len() + ", page ".len()..];
            let digits = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
            Some((at, source, after[..digits].parse().ok()?))
        };
        let first = self.sources().into_iter().filter_map(of).min_by_key(|(at, ..)| *at);
        first.map(|(_, source, page)| (source, page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::documents::Asked;

    fn part([left, top, right, bottom]: [f32; 4]) -> Part {
        Part {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_drawing_is_the_first_page_named_and_what_was_looked_at_of_it() {
        let documents = Documents::default();
        let of = "https://x.com/a.pdf";
        documents.note(&Asked {
            name: "a.pdf".to_owned(),
            of: of.to_owned(),
            address: None,
            is_usual: true,
        });
        let found = |text: &str| {
            let (_, page, part) = documents.drawing_in(text)?;
            Some((page, part))
        };
        let sources = "assumed: x\na.pdf, page 12, G2RL-1\na.pdf, page 3";
        assert_eq!(found(sources), Some((12, None)));
        documents.note_look(of, 12, part([0.1, 0.5, 0.3, 0.6]));
        documents.note_look(of, 12, part([0.2, 0.4, 0.5, 0.5]));
        documents.note_look(of, 3, part([0., 0., 1., 1.]));
        assert_eq!(found(sources), Some((12, Some(part([0.1, 0.4, 0.5, 0.6])))));
        assert_eq!(found("b.pdf, page 12"), None);
        assert_eq!(found("a.pdf, page x"), None);
    }
}
