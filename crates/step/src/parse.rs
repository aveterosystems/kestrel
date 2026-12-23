//! The text of a STEP file (ISO 10303-21) as records that can be looked up by number.

use std::{collections::HashMap, ops::Range};

/// A value in a record's list.
#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    Ref(u32),
    Number(f64),
    /// Between dots, such as `.T.`.
    Word(&'a [u8]),
    Text(&'a [u8]),
    List(Vec<Value<'a>>),
    /// Left out, or worked out from others.
    None,
}

impl<'a> Value<'a> {
    pub fn id(&self) -> Option<u32> {
        match self {
            Self::Ref(id) => Some(*id),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            // A measure with its type written out, such as `LENGTH_MEASURE(1.)`.
            Self::List(l) if l.len() == 1 => l[0].number(),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Value<'a>] {
        match self {
            Self::List(l) => l,
            _ => &[],
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.list().iter().filter_map(Self::id)
    }

    pub fn is_true(&self) -> bool {
        matches!(self, Self::Word(b"T"))
    }
}

/// Every record's name and where its values are. A record may be several under one number.
pub struct File<'a> {
    data: &'a [u8],
    records: HashMap<u32, Range<usize>>,
    parts: Vec<(&'a [u8], usize)>,
    /// Radians in one unit of an angle.
    pub angle: f64,
}

fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Skips blanks and comments.
fn skip(data: &[u8], mut i: usize) -> usize {
    loop {
        match data.get(i) {
            Some(c) if c.is_ascii_whitespace() => i += 1,
            Some(b'/') if data.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < data.len() && !data[i..].starts_with(b"*/") {
                    i += 1;
                }
                i = (i + 2).min(data.len());
            }
            _ => return i,
        }
    }
}

/// Past the end of a text that starts at `i`. Two quotes in a row stand for one.
fn past_text(data: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < data.len() {
        if data[i] == b'\'' {
            if data.get(i + 1) != Some(&b'\'') {
                return i + 1;
            }
            i += 1;
        }
        i += 1;
    }
    i
}

/// Past the bracket that closes the one at `i`.
fn past_list(data: &[u8], mut i: usize) -> usize {
    let mut depth = 0;
    while i < data.len() {
        match data[i] {
            b'\'' => {
                i = past_text(data, i);
                continue;
            }
            b'/' => {
                let past = skip(data, i);
                if past > i {
                    i = past;
                    continue;
                }
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            // Only a list that never closes gets this far.
            b';' => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

fn whole(data: &[u8], i: &mut usize) -> Option<u32> {
    let mut n: Option<u32> = None;
    while let Some(d) = data.get(*i).filter(|c| c.is_ascii_digit()) {
        n = Some(n.unwrap_or(0).checked_mul(10)?.checked_add((d - b'0') as u32)?);
        *i += 1;
    }
    n
}

impl<'a> File<'a> {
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
            i = skip(data, i + 1);
            let several = data.get(i) == Some(&b'(');
            i += several as usize;
            let first = file.parts.len();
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
                file.parts.push((name, i));
                i = past_list(data, i);
                if !several {
                    break;
                }
            }
            file.records.insert(id, first..file.parts.len());
        }
    }

    fn parts(&self, id: u32) -> &[(&'a [u8], usize)] {
        self.records.get(&id).map_or(&[], |r| &self.parts[r.clone()])
    }

    /// The name of a record, or of the first one when there are several.
    pub fn name(&self, id: u32) -> &'a str {
        let name = self.parts(id).first().map_or(&b""[..], |p| p.0);
        std::str::from_utf8(name).unwrap_or("")
    }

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
        let mut i = at + 1;
        self.list(&mut i, 0)
    }

    fn list(&self, i: &mut usize, depth: usize) -> Vec<Value<'a>> {
        let data = self.data;
        let mut out = vec![];
        loop {
            *i = skip(data, *i);
            let Some(&c) = data.get(*i) else { return out };
            let from = *i;
            *i += 1;
            match c {
                b')' | b';' => return out,
                b'$' | b'*' => out.push(Value::None),
                b'#' => out.push(whole(data, i).map_or(Value::None, Value::Ref)),
                b'\'' => {
                    *i = past_text(data, from);
                    out.push(Value::Text(
                        &data[(from + 1).min(*i)..(*i - 1).max(from + 1).min(data.len())],
                    ));
                }
                b'.' if !data.get(*i).is_some_and(u8::is_ascii_digit) => {
                    while data.get(*i).is_some_and(|&c| is_name(c)) {
                        *i += 1;
                    }
                    out.push(Value::Word(&data[from + 1..*i]));
                    *i += (data.get(*i) == Some(&b'.')) as usize;
                }
                b'(' if depth < 16 => out.push(Value::List(self.list(i, depth + 1))),
                b'(' => {
                    *i = past_list(data, from);
                    out.push(Value::None);
                }
                b'0'..=b'9' | b'-' | b'+' | b'.' => {
                    while data
                        .get(*i)
                        .is_some_and(|c| matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'-' | b'+'))
                    {
                        *i += 1;
                    }
                    let n = std::str::from_utf8(&data[from..*i])
                        .ok()
                        .and_then(|s| s.parse::<f64>().ok());
                    out.push(n.filter(|n| n.is_finite()).map_or(Value::None, Value::Number));
                }
                // The name in front of a value says nothing that its place does not.
                _ => {}
            }
        }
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
