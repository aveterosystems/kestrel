//! Net names as KiCad keeps them, with some characters written as words. `ecad-text` has the way back.
//!
//! Ported from KiCad: common/string_utils.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Copyright (C) 2020 CERN

/// A name as it is kept in a net: `/` only ever splits sheets.
pub fn escape(s: &str) -> String {
    s.replace('/', "{slash}").replace(['\n', '\r'], "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slashes_are_escaped_and_ends_of_lines_left_out() {
        assert_eq!(escape("I/O\n"), "I{slash}O");
    }
}
