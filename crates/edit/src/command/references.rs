//! New references for parts, as KiCad gives them: the letters, then the lowest number above all that the board has
//! with those letters.

use ecad_model::Board;

/// The next free reference with these letters, such as `H3` when the board has `H1` and `H2`.
pub(super) fn next_reference(board: &Board, letters: &str) -> String {
    let highest = board
        .footprints
        .iter()
        .filter_map(|f| number_after(f.reference(), letters))
        .max()
        .unwrap_or(0);
    format!("{letters}{}", highest + 1)
}

/// The letters a reference starts with, such as `R` of `R12`. `None` when it has no number to count on.
pub(super) fn letters_of(reference: &str) -> Option<&str> {
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    (letters.len() < reference.len() && !letters.is_empty()).then_some(letters)
}

fn number_after(reference: &str, letters: &str) -> Option<u64> {
    let digits = reference.strip_prefix(letters)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_numbers_are_told_apart() {
        assert_eq!(letters_of("R12"), Some("R"));
        assert_eq!(letters_of("REF**"), None);
        assert_eq!(letters_of("12"), None);
        assert_eq!(number_after("H7", "H"), Some(7));
        assert_eq!(number_after("HS7", "H"), None);
        assert_eq!(number_after("H", "H"), None);
    }
}
