//! What a Value says after the value itself: a tolerance, a voltage, a current, a power or a size,
//! as in `1k 5%`, `22uF 10V` or `10u/350V`.
//!
//! Not as KiCad, which hands the whole text to ngspice. That takes the last figure, so it simulates
//! 5 Ω and 10 F for the first two, and stops at the third.

/// `1k` of `1k 5%`, `10 uF` of `10 uF 50V` and `10u` of `10u/350V`. The whole text
/// when what follows the value is no figure, as in `1k tc1=0.01`, or may be a sum, as in `10k/2`.
pub(super) fn without_ratings(value: &str) -> &str {
    split_off(value.trim()).unwrap_or(value)
}

fn split_off(value: &str) -> Option<&str> {
    let after = |text: &'_ str, of: fn(char) -> bool| text.len() - text.trim_start_matches(of).len();
    let digits = after(value, |c| c.is_ascii_digit() || matches!(c, '.' | ','));
    if digits == 0 {
        return None;
    }
    let space = after(&value[digits..], char::is_whitespace);
    let mut end = digits;
    let unit = after(&value[digits + space..], char::is_alphabetic);
    if unit > 0 {
        end += space + unit;
        end += after(&value[end..], |c| c.is_ascii_digit());
    }
    let (number, rest) = value.split_at(end);
    let starts_with_digit = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    if let Some(rating) = rest.trim_start().strip_prefix('/') {
        let rating = rating.trim_start();
        let word = rating.split([' ', '/']).next()?;
        return (starts_with_digit(word) && word.ends_with(['V', 'W', 'A', '%'])).then_some(number);
    }
    let figure = rest.trim_start_matches([' ', ',', '(', '±']);
    let figure = figure.strip_prefix("+/-").unwrap_or(figure);
    // `4 700 5%` has a space between its thousands, so its first word isn't the value.
    let word = figure.split(' ').next()?;
    let is_thousands = unit == 0 && word.len() == 3 && word.bytes().all(|b| b.is_ascii_digit());
    (figure.len() < rest.len() && starts_with_digit(figure) && !is_thousands).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerances_and_ratings_are_left_off() {
        let cases = [
            ("1k 5%", "1k"),
            ("330 5 %", "330"),
            ("4k7 ±1% 0603", "4k7"),
            ("1k±5%", "1k"),
            ("1k +/-5%", "1k"),
            ("1k, 1%", "1k"),
            ("1k (1%)", "1k"),
            ("10 Ohm 5%", "10 Ohm"),
            ("1k 1/4W", "1k"),
            ("10m / 1W", "10m"),
            ("22uF 10V", "22uF"),
            ("10 uF 50V X7R", "10 uF"),
            ("10u/350V", "10u"),
            ("330u/6,3V", "330u"),
            ("10u 2A", "10u"),
        ];
        for (value, bare) in cases {
            assert_eq!(without_ratings(value), bare, "{value}");
        }
    }

    #[test]
    fn what_is_no_rating_stays() {
        for value in [
            "10k/2",
            "1k + 5",
            "1k tc1=0.01",
            "100n X7R",
            "4 700 5%",
            "{r} 5%",
            "5%",
            "",
        ] {
            assert_eq!(without_ratings(value), value);
        }
    }
}
