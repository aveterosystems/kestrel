//! Reading a sum and working it out on the way, the tightest operators first.

use super::{Value, functions, numbers};

/// How many brackets and signs may stand inside each other.
const DEEPEST: u32 = 64;

/// What a sum gives, or `None` when it makes no sense.
pub(super) fn worked_out(sum: &str) -> Option<Value> {
    let mut reader = Reader { rest: sum, depth: 0 };
    let value = reader.comparison()?;
    reader.skip_space();
    reader.rest.is_empty().then_some(value)
}

struct Reader<'a> {
    rest: &'a str,
    depth: u32,
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    /// Takes the first of these that comes next.
    fn take(&mut self, words: &[&'static str]) -> Option<&'static str> {
        self.skip_space();
        let word = words.iter().find(|word| self.rest.starts_with(**word))?;
        self.rest = &self.rest[word.len()..];
        Some(word)
    }

    fn comparison(&mut self) -> Option<Value> {
        let mut left = self.sum()?;
        while let Some(sign) = self.take(&["<=", ">=", "==", "!=", "<", ">"]) {
            let right = self.sum()?;
            left = Value::Number(f64::from(is_so(sign, &left, &right)?));
        }
        Some(left)
    }

    fn sum(&mut self) -> Option<Value> {
        let mut left = self.product()?;
        while let Some(sign) = self.take(&["+", "-"]) {
            let right = self.product()?;
            let is_text = matches!(left, Value::Text(_)) || matches!(right, Value::Text(_));
            left = if sign == "+" && is_text {
                Value::Text(left.text() + &right.text())
            } else {
                let (a, b) = (left.number()?, right.number()?);
                Value::Number(if sign == "+" { a + b } else { a - b })
            };
        }
        Some(left)
    }

    fn product(&mut self) -> Option<Value> {
        let mut left = self.signed()?;
        while let Some(sign) = self.take(&["*", "/", "%"]) {
            let right = self.signed()?;
            let (a, b) = (left.number()?, right.number()?);
            left = Value::Number(match sign {
                "*" => a * b,
                _ if b == 0.0 => return None,
                "/" => a / b,
                _ => a % b,
            });
        }
        Some(left)
    }

    fn signed(&mut self) -> Option<Value> {
        match self.take(&["-", "+"]) {
            Some(sign) => {
                let value = self.deeper(Self::signed)?;
                match sign {
                    "-" => Some(Value::Number(0.0 - value.number()?)),
                    _ => Some(value),
                }
            }
            None => self.power(),
        }
    }

    /// `2^3^2` is `2^(3^2)`.
    fn power(&mut self) -> Option<Value> {
        let base = self.single()?;
        if self.take(&["^"]).is_none() {
            return Some(base);
        }
        let exponent = self.deeper(Self::signed)?;
        Some(Value::Number(base.number()?.powf(exponent.number()?)))
    }

    fn single(&mut self) -> Option<Value> {
        self.skip_space();
        let first = self.rest.chars().next()?;
        if self.take(&["("]).is_some() {
            let value = self.deeper(Self::comparison)?;
            return self.take(&[")"]).map(|_| value);
        }
        if first.is_ascii_digit() || first == '.' {
            let (number, rest) = numbers::read(self.rest)?;
            self.rest = rest;
            return Some(Value::Number(number));
        }
        if first == '"' || first == '\'' {
            return self.quoted(first).map(Value::Text);
        }
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let end = self.rest.find(|c| !is_name(c)).unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        self.take(&["("])?;
        functions::call(name, self.deeper(Self::arguments)?)
    }

    fn arguments(&mut self) -> Option<Vec<Value>> {
        let mut values = Vec::new();
        if self.take(&[")"]).is_some() {
            return Some(values);
        }
        loop {
            values.push(self.comparison()?);
            if self.take(&[",", ")"])? == ")" {
                return Some(values);
            }
        }
    }

    fn quoted(&mut self, quote: char) -> Option<String> {
        let mut out = String::new();
        let mut letters = self.rest[1..].chars();
        loop {
            match letters.next()? {
                c if c == quote => break,
                '\n' => return None,
                '\\' => match letters.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    c @ ('\\' | '"' | '\'') => out.push(c),
                    c => out.extend(['\\', c]),
                },
                c => out.push(c),
            }
        }
        self.rest = letters.as_str();
        Some(out)
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.depth += 1;
        let value = if self.depth > DEEPEST { None } else { read(self) };
        self.depth -= 1;
        value
    }
}

fn is_so(sign: &str, left: &Value, right: &Value) -> Option<bool> {
    if let (Value::Text(a), Value::Text(b), "==" | "!=") = (left, right, sign) {
        return Some((a == b) == (sign == "=="));
    }
    let (a, b) = (left.number()?, right.number()?);
    Some(match sign {
        "<" => a < b,
        ">" => a > b,
        "<=" => a <= b,
        ">=" => a >= b,
        "==" => a == b,
        _ => a != b,
    })
}
