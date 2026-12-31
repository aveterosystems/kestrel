//! A part's tolerance, as KiCad projects write it: a `Tolerance` field such as `±1%`, `5 %` or
//! `±0.25pF`, which is how KiCad's own libraries and most projects in its demos keep it, or else a
//! Value that ends in one, such as `10k 1%`.

use crate::number;

/// How far either way the part may be from `value`, in its own unit, from what
/// [`crate::Element::tolerance`] has. `None` when it has none.
pub fn tolerance(written: &str, value: f64) -> Option<f64> {
    let text = written.trim().trim_start_matches(['±', '+', '-', '/']).trim();
    let found = match text.strip_suffix('%') {
        Some(percent) => number(percent)? / 100.0 * value.abs(),
        None => number(text)?,
    };
    (found.is_finite() && found > 0.0).then_some(found)
}

/// The tolerance a part has written: its Tolerance field, or what its Value ends in after a space
/// when that ends in `%`. Empty when neither has one.
pub(crate) fn written(field: &str, value_field: &str) -> String {
    let field = field.trim();
    if !field.is_empty() {
        return field.to_owned();
    }
    let mut words = value_field.split_whitespace();
    match (words.next_back(), words.next()) {
        (Some(last), Some(_)) if last.ends_with('%') => last.to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerances_are_read_as_projects_write_them() {
        let close = |found: Option<f64>, exact: f64| found.is_some_and(|f| (f / exact - 1.0).abs() < 1e-9);
        let of = |field: &str, value_field: &str, value| tolerance(&written(field, value_field), value);
        assert!(close(of("±1%", "10k", 1e4), 100.0));
        assert!(close(of("5 %", "10k", 1e4), 500.0));
        assert!(close(of("+/-10%", "", 1e-6), 1e-7));
        assert!(close(of("±0.25pF", "10p", 1e-11), 0.25e-12));
        assert!(close(of("", "10k 1%", 1e4), 100.0));
        assert!(close(of("0.1%", "10k 5%", 1e4), 10.0));
    }

    #[test]
    fn what_is_no_tolerance_gives_none() {
        let cases = [
            ("~", "1k"),
            ("_", "1k"),
            ("", "1k"),
            ("", "1%"),
            ("0%", "1k"),
            ("template_tolerance", "1k"),
        ];
        for (field, value) in cases {
            assert_eq!(tolerance(&written(field, value), 1e3), None, "{field} {value}");
        }
    }
}
