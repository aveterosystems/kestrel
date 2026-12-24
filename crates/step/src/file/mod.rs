//! The text of a STEP file (ISO 10303-21) as records that can be looked up by number.
//!
//! `value` is what a record holds and `values` reads it, only when asked. `text` finds the way
//! past blanks, texts and brackets.

mod text;
mod value;
mod values;

use std::{collections::HashMap, ops::Range};

use text::{is_name, past_list, past_text, skip, whole};
pub use value::Value;

/// Every record's name and where its values are. A record may be several under one number.
pub struct File<'a> {
    data: &'a [u8],
    records: HashMap<u32, Range<usize>>,
    parts: Vec<(&'a [u8], usize)>,
    /// Radians in one unit of an angle.
    pub angle: f64,
}

impl<'a> File<'a> {
    /// Notes where every record is.
    pub fn new(data: &'a [u8]) -> Self {
        let mut file = Self {
            data,
            records: HashMap::new(),
            parts: vec![],
            angle: 1.0,
        };
        let mut i = data.windows(5).position(|w| w == b"DATA;").map_or(0, |p| p + 5);
        loop {
            i = skip(data, i);
            let Some(&c) = data.get(i) else { return file };
            if c == b'\'' {
                i = past_text(data, i);
                continue;
            }
            i += 1;
            if c != b'#' {
                continue;
            }
            let Some(id) = whole(data, &mut i) else { continue };
            i = skip(data, i);
            if data.get(i) != Some(&b'=') {
                continue;
            }
            i = file.add(id, skip(data, i + 1));
        }
    }

    /// Notes the record that starts at `i`, and gives the place after it.
    fn add(&mut self, id: u32, mut i: usize) -> usize {
        let data = self.data;
        let several = data.get(i) == Some(&b'(');
        i += several as usize;
        let first = self.parts.len();
        loop {
            i = skip(data, i);
            let from = i;
            while data.get(i).is_some_and(|&c| is_name(c)) {
                i += 1;
            }
            let name = &data[from..i];
            i = skip(data, i);
            if data.get(i) != Some(&b'(') {
                break;
            }
            self.parts.push((name, i));
            i = past_list(data, i);
            if !several {
                break;
            }
        }
        self.records.insert(id, first..self.parts.len());
        i
    }

    fn parts(&self, id: u32) -> &[(&'a [u8], usize)] {
        self.records.get(&id).map_or(&[], |r| &self.parts[r.clone()])
    }

    /// The name of a record, or of the first one when there are several.
    pub fn name(&self, id: u32) -> &'a str {
        let name = self.parts(id).first().map_or(&b""[..], |p| p.0);
        std::str::from_utf8(name).unwrap_or("")
    }

    /// Whether one of the records under this number has the name.
    pub fn is(&self, id: u32, name: &str) -> bool {
        self.parts(id).iter().any(|p| p.0 == name.as_bytes())
    }

    /// The values of the record with this name.
    pub fn get(&self, id: u32, name: &str) -> Option<Vec<Value<'a>>> {
        let part = self.parts(id).iter().find(|p| p.0 == name.as_bytes())?;
        Some(self.values(part.1))
    }

    /// The values of a record, whatever its name.
    pub fn any(&self, id: u32) -> Vec<Value<'a>> {
        self.parts(id).iter().flat_map(|p| self.values(p.1)).collect()
    }

    /// Every record that has one of these names, in the order of their numbers.
    pub fn all(&self, wanted: impl Fn(&str) -> bool) -> Vec<u32> {
        let mut out: Vec<u32> = self
            .records
            .iter()
            .filter(|(_, r)| {
                self.parts[(*r).clone()]
                    .iter()
                    .any(|p| std::str::from_utf8(p.0).is_ok_and(&wanted))
            })
            .map(|(id, _)| *id)
            .collect();
        out.sort_unstable();
        out
    }

    fn values(&self, at: usize) -> Vec<Value<'a>> {
        values::values(self.data, &mut (at + 1), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_of_every_kind() {
        let f = File::new(
            b"HEADER; FILE_NAME('#1=X(1)'); ENDSEC; DATA; /* #9=Y(); */\n#1 = POINT ( 'it''s; (a)', ( 1., -2.5E-1 ,.5), $, * , .T. , #2 );\
              #2=(A(1)B((#1,#3))C());#3=M(LENGTH_MEASURE(3.));#4=BROKEN((1,2;#5=LAST(7);",
        );
        assert_eq!(f.name(1), "POINT");
        let v = f.get(1, "POINT").unwrap();
        assert_eq!(v[0], Value::Text(b"it''s; (a)"));
        assert_eq!(
            v[1].list().iter().filter_map(Value::number).collect::<Vec<_>>(),
            [1.0, -0.25, 0.5]
        );
        assert_eq!(
            (&v[2], &v[3], v[4].is_true(), v[5].id()),
            (&Value::None, &Value::None, true, Some(2))
        );
        assert_eq!(f.get(2, "B").unwrap()[0].ids().collect::<Vec<_>>(), [1, 3]);
        assert!(f.is(2, "C") && !f.is(2, "D"));
        assert_eq!(f.get(3, "M").unwrap()[0].number(), Some(3.0));
        assert_eq!(f.get(5, "LAST").unwrap()[0].number(), Some(7.0));
        assert_eq!(f.name(9), "");
        assert_eq!(f.all(|n| n == "A" || n == "M"), [2, 3]);
    }
}
