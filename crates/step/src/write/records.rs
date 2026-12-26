//! The records of the file being written, numbered as they come, and the values in them as ISO 10303-21 spells them.

use std::fmt::Write;

use glam::DVec3;

/// The text of the data section, and the number the next record gets.
pub(super) struct Records {
    pub text: String,
    next: u32,
}

impl Records {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            next: 1,
        }
    }

    /// Writes a record, such as `CARTESIAN_POINT('',(0.,0.,0.))`, and gives its number.
    pub fn add(&mut self, record: &str) -> u32 {
        let id = self.take(1);
        let _ = writeln!(self.text, "#{id}={record};");
        id
    }

    /// Keeps `count` numbers for records that are written some other way, and gives the first.
    pub fn take(&mut self, count: u32) -> u32 {
        let first = self.next;
        self.next += count;
        first
    }

    /// Writes a record under a number that was kept for it.
    pub fn put(&mut self, id: u32, record: &str) {
        let _ = writeln!(self.text, "#{id}={record};");
    }

    pub fn point(&mut self, p: DVec3) -> u32 {
        self.add(&format!(
            "CARTESIAN_POINT('',({},{},{}))",
            real(p.x),
            real(p.y),
            real(p.z)
        ))
    }

    /// A direction, which need not be of length one.
    pub fn direction(&mut self, d: DVec3) -> u32 {
        let d = d.normalize_or_zero();
        self.add(&format!("DIRECTION('',({},{},{}))", real(d.x), real(d.y), real(d.z)))
    }

    /// A frame at `at` with its z along `up` and its x along `across`.
    pub fn axis(&mut self, at: DVec3, up: DVec3, across: DVec3) -> u32 {
        let (at, up, across) = (self.point(at), self.direction(up), self.direction(across));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{at},#{up},#{across})"))
    }

    /// A straight edge from one corner to another, which must not be the same place.
    pub fn line_edge(&mut self, (a, at): (u32, DVec3), (b, to): (u32, DVec3)) -> u32 {
        let start = self.point(at);
        let way = self.direction(to - at);
        let vector = self.add(&format!("VECTOR('',#{way},{})", real(at.distance(to))));
        let line = self.add(&format!("LINE('',#{start},#{vector})"));
        self.add(&format!("EDGE_CURVE('',#{a},#{b},#{line},.T.)"))
    }

    /// A corner where edges meet.
    pub fn vertex(&mut self, at: DVec3) -> u32 {
        let point = self.point(at);
        self.add(&format!("VERTEX_POINT('',#{point})"))
    }

    /// A flat face bounded by loops of edges, each an edge and whether it runs its own way. The first loop is the
    /// outside.
    pub fn flat_face(&mut self, plane: u32, loops: &[Vec<(u32, bool)>]) -> u32 {
        let mut bounds = vec![];
        for (i, edges) in loops.iter().enumerate() {
            let oriented: Vec<String> = edges
                .iter()
                .map(|(edge, same)| {
                    format!(
                        "#{}",
                        self.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{})", truth(*same)))
                    )
                })
                .collect();
            let ring = self.add(&format!("EDGE_LOOP('',({}))", oriented.join(",")));
            let kind = if i == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
            bounds.push(format!("#{}", self.add(&format!("{kind}('',#{ring},.T.)"))));
        }
        let surface = self.add(&format!("PLANE('',#{plane})"));
        self.add(&format!("ADVANCED_FACE('',({}),#{surface},.T.)", bounds.join(",")))
    }

    /// Gives an item a colour, and the record that says so.
    pub fn colour(&mut self, item: u32, [r, g, b, _]: [f32; 4]) -> u32 {
        let rgb = self.add(&format!(
            "COLOUR_RGB('',{},{},{})",
            real(r.into()),
            real(g.into()),
            real(b.into())
        ));
        let fill = self.add(&format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"));
        let style = self.add(&format!("FILL_AREA_STYLE('',(#{fill}))"));
        let area = self.add(&format!("SURFACE_STYLE_FILL_AREA(#{style})"));
        let side = self.add(&format!("SURFACE_SIDE_STYLE('',(#{area}))"));
        let usage = self.add(&format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
        let assigned = self.add(&format!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"));
        self.add(&format!("STYLED_ITEM('color',(#{assigned}),#{item})"))
    }
}

/// A list of records, as `(#1,#2)`.
pub(super) fn list(ids: &[u32]) -> String {
    let all: Vec<String> = ids.iter().map(|id| format!("#{id}")).collect();
    format!("({})", all.join(","))
}

/// A number to a nanometre, which always has its point, as in `2.` or `-0.5`.
pub(super) fn real(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let text = format!("{v:.6}");
    let text = text.trim_end_matches('0');
    match text {
        "-0." | "0." => "0.".to_owned(),
        _ => text.to_owned(),
    }
}

/// A text in quotes. Quotes and backslashes are doubled, and letters beyond ASCII are written as UTF-16.
pub(super) fn text(words: &str) -> String {
    let mut out = String::from("'");
    for c in words.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => {
                out.push_str("\\X2\\");
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(out, "{unit:04X}");
                }
                out.push_str("\\X0\\");
            }
        }
    }
    out.push('\'');
    out
}

fn truth(on: bool) -> &'static str {
    if on { ".T." } else { ".F." }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_always_have_their_point() {
        assert_eq!(real(2.0), "2.");
        assert_eq!(real(-0.5), "-0.5");
        assert_eq!(real(-0.0000001), "0.");
        assert_eq!(real(1.234_567_89), "1.234568");
        assert_eq!(real(f64::NAN), "0.");
    }

    #[test]
    fn texts_are_escaped() {
        assert_eq!(text("it's"), "'it''s'");
        assert_eq!(text("a\\b"), "'a\\\\b'");
        assert_eq!(text("Ω1"), "'\\X2\\03A9\\X0\\1'");
    }
}
