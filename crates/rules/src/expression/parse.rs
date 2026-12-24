//! From the text of an expression to its tree.
//!
//! The order of precedence is that of KiCad's `common/libeval_compiler/grammar.lemon`, where `||`
//! binds closer than `&&`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use super::{Function, Node, Operator, Property, Subject, Value};

/// How deep brackets may go, so that a damaged file cannot use up the stack.
const DEEPEST: usize = 64;

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Text(String),
    Name(String),
    Operator(Operator),
    Not,
    Dot,
    Comma,
    Open,
    Close,
}

pub(super) fn parse(source: &str) -> Result<Node, String> {
    let tokens = tokens(source)?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        depth: 0,
    };
    let root = parser.level(0)?;
    match parser.tokens.get(parser.at) {
        None => Ok(root),
        Some(extra) => Err(format!("{} is not expected here", describe(extra))),
    }
}

fn describe(token: &Token) -> String {
    match token {
        Token::Number(n) => format!("the number {n}"),
        Token::Text(text) => format!("'{text}'"),
        Token::Name(name) => format!("\"{name}\""),
        Token::Operator(_) | Token::Not => "an operator".to_owned(),
        Token::Dot => "a dot".to_owned(),
        Token::Comma => "a comma".to_owned(),
        Token::Open | Token::Close => "a bracket".to_owned(),
    }
}

/// How much one of a unit is in nanometres, degrees or attoseconds.
fn unit(name: &str) -> Option<f64> {
    Some(match name {
        "mm" => 1e6,
        "mil" => 25_400.0,
        "in" | "\"" => 25_400_000.0,
        "deg" | "°" => 1.0,
        "ps" => 1e6,
        "fs" => 1e3,
        _ => return None,
    })
}

const SYMBOLS: [(&str, Token); 17] = [
    ("&&", Token::Operator(Operator::And)),
    ("||", Token::Operator(Operator::Or)),
    ("==", Token::Operator(Operator::Equal)),
    ("!=", Token::Operator(Operator::Unequal)),
    ("<=", Token::Operator(Operator::LessOrEqual)),
    (">=", Token::Operator(Operator::GreaterOrEqual)),
    ("<", Token::Operator(Operator::Less)),
    (">", Token::Operator(Operator::Greater)),
    ("+", Token::Operator(Operator::Add)),
    ("-", Token::Operator(Operator::Subtract)),
    ("*", Token::Operator(Operator::Multiply)),
    ("/", Token::Operator(Operator::Divide)),
    ("!", Token::Not),
    (".", Token::Dot),
    (",", Token::Comma),
    ("(", Token::Open),
    (")", Token::Close),
];

fn tokens(source: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut rest = source.trim_start();
    while let Some(first) = rest.chars().next() {
        let (token, after) = if first == '\'' {
            text(&rest[1..])?
        } else if first.is_ascii_digit() || (first == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit())) {
            number(rest)?
        } else if first.is_alphabetic() || first == '_' {
            let end = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            (Token::Name(rest[..end].to_owned()), &rest[end..])
        } else {
            let symbol = SYMBOLS.iter().find(|(symbol, _)| rest.starts_with(symbol));
            let (symbol, token) = symbol.ok_or_else(|| format!("\"{first}\" is not expected here"))?;
            (token.clone(), &rest[symbol.len()..])
        };
        out.push(token);
        rest = after.trim_start();
    }
    Ok(out)
}

/// Text up to the closing quote, where `\'` is a quote inside it. A missing one is forgiven, as
/// KiCad does.
fn text(source: &str) -> Result<(Token, &str), String> {
    let mut out = String::new();
    let mut chars = source.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\'' => return Ok((Token::Text(out), &source[at + 1..])),
            '\\' if source[at + 1..].starts_with('\'') => {
                chars.next();
                out.push('\'');
            }
            _ => out.push(c),
        }
    }
    Ok((Token::Text(out), ""))
}

fn number(source: &str) -> Result<(Token, &str), String> {
    let end = source
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(source.len());
    let value: f64 = source[..end]
        .parse()
        .map_err(|_| format!("\"{}\" is not a number", &source[..end]))?;
    let after = source[end..].trim_start();
    let letters = after
        .find(|c: char| !c.is_alphabetic() && c != '°' && c != '"')
        .unwrap_or(after.len());
    match &after[..letters] {
        "" => Ok((Token::Number(value), &source[end..])),
        name => match unit(name) {
            Some(unit) => Ok((Token::Number(value * unit), &after[letters..])),
            None => Err(format!("\"{name}\" is not a unit: use mm, in, mil, deg, fs or ps")),
        },
    }
}

/// Operators from the loosest to the closest.
const LEVELS: [&[Operator]; 5] = [
    &[Operator::And],
    &[Operator::Or],
    &[
        Operator::Equal,
        Operator::Unequal,
        Operator::Less,
        Operator::LessOrEqual,
        Operator::Greater,
        Operator::GreaterOrEqual,
    ],
    &[Operator::Add, Operator::Subtract],
    &[Operator::Multiply, Operator::Divide],
];

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    depth: usize,
}

impl Parser<'_> {
    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn take(&mut self, wanted: &Token) -> bool {
        let found = self.tokens.get(self.at) == Some(wanted);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, wanted: &Token) -> Result<(), String> {
        match self.take(wanted) {
            true => Ok(()),
            false => Err(format!("{} is missing", describe(wanted))),
        }
    }

    fn level(&mut self, level: usize) -> Result<Node, String> {
        let Some(operators) = LEVELS.get(level) else {
            return self.single();
        };
        let mut left = self.level(level + 1)?;
        while let Some(Token::Operator(operator)) = self.tokens.get(self.at)
            && operators.contains(operator)
        {
            self.at += 1;
            let right = self.level(level + 1)?;
            left = Node::Two(*operator, Box::new([left, right]));
        }
        Ok(left)
    }

    fn single(&mut self) -> Result<Node, String> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err("the expression is too deep".to_owned());
        }
        let node = match self.next() {
            Some(Token::Number(n)) => Node::Value(Value::Number(n)),
            Some(Token::Text(text)) if text.contains(['*', '?']) => Node::Value(Value::Wildcard(text.into())),
            Some(Token::Text(text)) => Node::Value(Value::Text(text.into())),
            Some(Token::Not) => Node::Not(Box::new(self.single()?)),
            Some(Token::Operator(Operator::Subtract)) => {
                let zero = Node::Value(Value::Number(0.0));
                Node::Two(Operator::Subtract, Box::new([zero, self.single()?]))
            }
            Some(Token::Open) => {
                let inside = self.level(0)?;
                self.expect(&Token::Close)?;
                inside
            }
            Some(Token::Name(name)) => self.named(&name)?,
            Some(other) => return Err(format!("{} is not expected here", describe(&other))),
            None => return Err("the expression ends too early".to_owned()),
        };
        self.depth -= 1;
        Ok(node)
    }

    /// `A.Width`, `A.isPlated()`, `L` or `null`.
    fn named(&mut self, name: &str) -> Result<Node, String> {
        let subject = match name {
            "A" | "AB" => Subject::A,
            "B" => Subject::B,
            "L" => return Ok(Node::Property(Subject::Layer, Property::Layer)),
            _ if name.eq_ignore_ascii_case("null") => return Ok(Node::Value(Value::Null)),
            _ => return Err(format!("\"{name}\" is not known: use A, B, AB or L")),
        };
        self.expect(&Token::Dot)?;
        let Some(Token::Name(member)) = self.next() else {
            return Err(format!("nothing follows \"{name}.\""));
        };
        if !self.take(&Token::Open) {
            return Property::named(&member)
                .map(|property| Node::Property(subject, property))
                .ok_or_else(|| format!("\"{member}\" is not a property"));
        }
        let function = Function::named(&member).ok_or_else(|| format!("\"{member}\" is not a function"))?;
        let mut arguments = Vec::new();
        while !self.take(&Token::Close) {
            if !arguments.is_empty() {
                self.expect(&Token::Comma)?;
            }
            arguments.push(self.level(0)?);
        }
        if arguments.len() != function.arguments() {
            return Err(format!("{member}() takes {} arguments", function.arguments()));
        }
        Ok(Node::Call(subject, function, arguments))
    }
}
