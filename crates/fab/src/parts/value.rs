//! Reading the values of parts, to tell that `4k7` and `4.7 kΩ` are the same and `1m` and `1M` are not.
//!
//! What is not clearly an amount stays a word, and words are only the same when they are written the same.

/// A value as read: its amounts and its other words, in their order. Two values are the same if these are.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Value(Vec<Word>);

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Word {
    Amount(Amount),
    Other(String),
}

/// `digits` × 10^`power` of a unit. The last digit is never 0, so that equal amounts look the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Amount {
    digits: u64,
    power: i32,
    unit: Option<Unit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Unit {
    Ohm,
    Farad,
    Henry,
    Volt,
    Ampere,
    Watt,
    Hertz,
}

impl Value {
    /// Reads a value. The letters of the part's reference tell what `10k` or `100n` is measured in.
    pub(super) fn read(text: &str, letters: &str) -> Self {
        let words: Vec<&str> = split(text);
        let mut read = vec![];
        let mut at = 0;
        while at < words.len() {
            // People also write `10 kΩ` and `10k ohm`.
            let joined = words.get(at + 1).and_then(|next| join(words[at], next));
            if let Some(amount) = joined.as_deref().and_then(amount) {
                read.push(Word::Amount(amount.on(letters)));
                at += 2;
                continue;
            }
            // A bare number is ohms on a resistor. Elsewhere it can be a code, such as 104 on a capacitor, or a type.
            let is_clear = !is_number(words[at]) || is_resistor(letters);
            let word = match amount(words[at]).filter(|_| is_clear) {
                Some(amount) => Word::Amount(amount.on(letters)),
                None => Word::Other(words[at].to_owned()),
            };
            read.push(word);
            at += 1;
        }
        Self(read)
    }

    pub(super) fn has_amount(&self) -> bool {
        self.0.iter().any(|word| matches!(word, Word::Amount(_)))
    }

    /// What to order values by when they start with an amount: what it is measured in, and then how much it is.
    pub(super) fn size(&self) -> Option<(usize, f64)> {
        match self.0.first()? {
            Word::Amount(a) => Some((
                a.unit.map_or(0, |u| u as usize + 1),
                a.digits as f64 * 10f64.powi(a.power),
            )),
            Word::Other(_) => None,
        }
    }
}

impl Amount {
    fn new(digits: u64, power: i32, unit: Option<Unit>) -> Self {
        let mut amount = Self { digits, power, unit };
        if digits == 0 {
            amount.power = 0;
        }
        while amount.digits != 0 && amount.digits.is_multiple_of(10) {
            amount.digits /= 10;
            amount.power += 1;
        }
        amount
    }

    /// Fills in the unit that nobody writes on a resistor, a capacitor or an inductor.
    fn on(mut self, letters: &str) -> Self {
        self.unit = self.unit.or(match letters {
            _ if is_resistor(letters) => Some(Unit::Ohm),
            "C" => Some(Unit::Farad),
            "L" => Some(Unit::Henry),
            _ => None,
        });
        self
    }
}

fn is_resistor(letters: &str) -> bool {
    matches!(letters, "R" | "RN" | "RV")
}

/// Splits at spaces, slashes and semicolons, and at commas that are not inside a number.
fn split(text: &str) -> Vec<&str> {
    let mut words = vec![];
    let mut from = 0;
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    for (at, c) in text.char_indices() {
        let after = at + c.len_utf8();
        let is_between = match c {
            ',' => !(digit(text[..at].chars().next_back()) && digit(text[after..].chars().next())),
            _ => c.is_whitespace() || matches!(c, '/' | ';'),
        };
        if is_between {
            words.push(&text[from..at]);
            from = after;
        }
    }
    words.push(&text[from..]);
    words.retain(|word| !word.is_empty());
    words
}

/// Two words that are one amount: a number and what it is measured in.
fn join(number: &str, rest: &str) -> Option<String> {
    let is_unit = |text: &str| unit(text).is_some();
    let scaled = |text: &str| {
        let mut chars = text.chars();
        chars.next().and_then(prefix).is_some() && (chars.as_str().is_empty() || is_unit(chars.as_str()))
    };
    let fits = if is_number(number) {
        is_unit(rest) || scaled(rest)
    } else {
        is_unit(rest) && amount(number).is_some_and(|a| a.unit.is_none())
    };
    fits.then(|| format!("{number}{rest}"))
}

fn is_number(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
}

/// Reads one word such as `4.7k`, `4k7`, `100nF` or `R47`.
fn amount(word: &str) -> Option<Amount> {
    let (whole, rest) = digits(word);
    if whole.is_empty() {
        // `R47` is 0.47 Ω, and `.1u` is 0.1 µ.
        let (part, end) = digits(rest.strip_prefix(['R', '.'])?);
        return match (part, end) {
            ("", _) => None,
            (_, "") if rest.starts_with('R') => scaled("0", part, "Ω"),
            _ if rest.starts_with('R') => None,
            _ => scaled("0", part, end),
        };
    }
    // `0402` is a size.
    if whole.len() > 1 && whole.starts_with('0') {
        return None;
    }
    if let Some(after) = rest.strip_prefix(['.', ',']) {
        let (part, end) = digits(after);
        // `1,000` is a thousand to some and one to others.
        let is_unclear = rest.starts_with(',') && part.len() == 3;
        if part.is_empty() || is_unclear {
            return None;
        }
        return scaled(whole, part, end);
    }
    // In `4k7` the letter stands where the point is.
    let sign = rest.chars().next();
    let (part, end) = digits(&rest[sign.map_or(0, char::len_utf8)..]);
    match sign {
        Some(sign) if !part.is_empty() && part.len() <= 3 => {
            let letter = if sign == 'r' { 'R' } else { sign };
            scaled(whole, part, &format!("{letter}{end}"))
        }
        _ => scaled(whole, "", rest),
    }
}

/// A number with what follows it, which is a prefix, a unit, both or nothing.
fn scaled(whole: &str, part: &str, after: &str) -> Option<Amount> {
    let digits: u64 = format!("{whole}{part}").parse().ok()?;
    let power = -(part.len() as i32);
    if after.is_empty() {
        return Some(Amount::new(digits, power, None));
    }
    if let Some(unit) = unit(after) {
        return Some(Amount::new(digits, power, Some(unit)));
    }
    let sign = after.chars().next()?;
    let rest = &after[sign.len_utf8()..];
    let measured = unit(rest);
    if !rest.is_empty() && measured.is_none() {
        return None;
    }
    let small = matches!(measured, Some(Unit::Farad | Unit::Henry));
    let by = match sign {
        // `100NF` and `10UH` can only be small, while `10MF` was once a microfarad.
        'P' | 'U' | 'N' if small => prefix(sign.to_ascii_lowercase()),
        'M' if small => None,
        _ => prefix(sign),
    }?;
    Some(Amount::new(digits, power + by, measured))
}

/// The power of ten of a prefix. `m` and `M` are far apart, but nobody means anything else by `K`.
fn prefix(sign: char) -> Option<i32> {
    Some(match sign {
        'p' => -12,
        'n' => -9,
        // The micro sign and the Greek letter look the same.
        'u' | '\u{b5}' | '\u{3bc}' => -6,
        'm' => -3,
        'k' | 'K' => 3,
        'M' => 6,
        'G' => 9,
        _ => return None,
    })
}

fn unit(text: &str) -> Option<Unit> {
    Some(match text {
        // The ohm sign and the Greek letter look the same.
        "R" | "r" | "\u{3a9}" | "\u{2126}" => Unit::Ohm,
        "F" | "f" => Unit::Farad,
        "H" | "h" => Unit::Henry,
        "V" | "v" => Unit::Volt,
        "A" => Unit::Ampere,
        "W" => Unit::Watt,
        _ if text.eq_ignore_ascii_case("ohm") || text.eq_ignore_ascii_case("ohms") => Unit::Ohm,
        _ if text.eq_ignore_ascii_case("hz") => Unit::Hertz,
        _ => return None,
    })
}

/// The digits a text starts with, and the rest.
fn digits(text: &str) -> (&str, &str) {
    text.split_at(text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(letters: &str, one: &str, other: &str) -> bool {
        Value::read(one, letters) == Value::read(other, letters)
    }

    #[test]
    fn one_value_written_in_many_ways_is_the_same() {
        let cases: [(&str, &[&str]); 9] = [
            (
                "R",
                &[
                    "10k",
                    "10K",
                    "10 kΩ",
                    "10 k\u{2126}",
                    "10000",
                    "10k0",
                    "10.0k",
                    "10kohm",
                    "10 k",
                    "10k Ohm",
                    "0.01M",
                ],
            ),
            (
                "R",
                &["4k7", "4.7k", "4,7k", "4K7", "4700", "4.7 kΩ", "4700R", "4700 ohms"],
            ),
            ("R", &["0", "0R", "0 Ω", "0k", "0.0"]),
            ("R", &["R47", "0R47", "0.47", "0.47R", "470m", ".47", "470 mΩ"]),
            (
                "C",
                &[
                    "100n",
                    "0.1uF",
                    "0.1 µF",
                    "0.1 \u{3bc}F",
                    "100nF",
                    "100NF",
                    ".1u",
                    "100000pF",
                    "0u1",
                    "100 n",
                ],
            ),
            ("C", &["10uF 16V", "10u/16V", "10µF, 16 V", "10uF;16v"]),
            ("L", &["4u7", "4.7uH", "4.7 µH", "4700n", "4.7UH"]),
            ("Y", &["16MHz", "16 MHz", "16.000MHz", "16000kHz"]),
            ("RN", &["10k", "10kΩ"]),
        ];
        for (letters, ways) in cases {
            for way in ways {
                assert!(
                    same(letters, ways[0], way),
                    "{way} is {}: {:?}",
                    ways[0],
                    Value::read(way, letters)
                );
                assert!(Value::read(way, letters).has_amount(), "{way}");
            }
        }
    }

    #[test]
    fn values_that_could_differ_are_not_the_same() {
        let cases = [
            ("R", "1m", "1M"),
            ("Y", "16mHz", "16MHz"),
            ("R", "10k", "10k 1%"),
            ("R", "10k 1%", "10k 5%"),
            ("R", "10k", "100k"),
            ("R", "4k7", "47k"),
            ("R", "1,000k", "1k"),
            ("R", "1,000", "1000"),
            ("R", "0402", "402"),
            ("C", "10MF", "10mF"),
            ("C", "10MF", "10uF"),
            ("C", "104", "104F"),
            ("C", "100n X7R", "100n C0G"),
            ("C", "100n X7R", "100n x7r"),
            ("C", "100n 50V", "100n 16V"),
            ("C", "10u", "10uH"),
            ("D", "1N4148", "1n4148"),
            ("FB", "600", "600R"),
            ("U", "LM358", "lm358"),
            ("Q", "2N7002", "2n7002"),
            ("J", "5", "5.0"),
        ];
        for (letters, one, other) in cases {
            assert!(!same(letters, one, other), "{one} and {other} on {letters}");
        }
    }

    #[test]
    fn odd_texts_do_no_harm() {
        for text in [
            "",
            " ",
            ",",
            "µ",
            "99999999999999999999999k",
            "4é7",
            "R",
            ".",
            "1.",
            "k",
            "Ω",
            "1 µ é",
            "12,",
            "0R0R0",
        ] {
            let _ = Value::read(text, "R");
        }
        assert_eq!(Value::read("4k7", "R").size(), Some((1, 4700.)));
        assert_eq!(Value::read("LM358", "U").size(), None);
    }
}
