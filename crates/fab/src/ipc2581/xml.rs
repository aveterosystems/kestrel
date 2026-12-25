//! Writing XML with indents, and lengths as the file has them.

use ecad_model::{Nm, Point, to_mm};

/// A document being written, element by element.
#[derive(Default)]
pub(super) struct Xml {
    pub out: String,
    open: Vec<&'static str>,
}

impl Xml {
    /// Starts an element that has others inside.
    pub(super) fn open(&mut self, tag: &'static str, attributes: &[(&str, String)]) {
        self.start(tag, attributes);
        self.out.push_str(">\n");
        self.open.push(tag);
    }

    /// An element with nothing inside.
    pub(super) fn empty(&mut self, tag: &str, attributes: &[(&str, String)]) {
        self.start(tag, attributes);
        self.out.push_str("/>\n");
    }

    /// Ends the element opened last.
    pub(super) fn close(&mut self) {
        let tag = self.open.pop().unwrap_or_default();
        self.indent();
        self.out.push_str("</");
        self.out.push_str(tag);
        self.out.push_str(">\n");
    }

    fn start(&mut self, tag: &str, attributes: &[(&str, String)]) {
        self.indent();
        self.out.push('<');
        self.out.push_str(tag);
        for (name, value) in attributes {
            self.out.push(' ');
            self.out.push_str(name);
            self.out.push_str("=\"");
            escape(value, &mut self.out);
            self.out.push('"');
        }
    }

    fn indent(&mut self) {
        for _ in 0..self.open.len() {
            self.out.push_str("  ");
        }
    }
}

/// A length in millimetres, with no more figures than it needs.
pub(super) fn mm(length: Nm) -> String {
    number(to_mm(length))
}

/// A number with at most six decimals and no zeros at the end.
pub(super) fn number(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" | "" => "0".to_owned(),
        text => text.to_owned(),
    }
}

/// A place as `x` and `y` attributes, with y going up as the file has it.
pub(super) fn place(at: Point, origin: Point) -> [(&'static str, String); 2] {
    [("x", mm(at.x - origin.x)), ("y", mm(origin.y - at.y))]
}

/// A name the file accepts, which may hold one colon at most.
pub(super) fn name(text: &str) -> String {
    let text = if text.is_empty() { "_" } else { text };
    text.replace(':', "_")
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML 1.0 has no place for other control characters.
            '\n' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_no_figures_they_do_not_need() {
        assert_eq!(number(1.5), "1.5");
        assert_eq!(number(2.0), "2");
        assert_eq!(number(-0.0000001), "0");
        assert_eq!(mm(1_234_567), "1.234567");
    }

    #[test]
    fn text_is_escaped_and_elements_nest() {
        let mut xml = Xml::default();
        xml.open("A", &[("n", "a<b & \"c\"\u{1}".into())]);
        xml.empty("B", &[]);
        xml.close();
        assert_eq!(xml.out, "<A n=\"a&lt;b &amp; &quot;c&quot;\">\n  <B/>\n</A>\n");
    }
}
