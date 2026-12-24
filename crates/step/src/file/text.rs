//! Finding the way through the text of a file.

/// Whether the character can be part of a name.
pub(super) fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Skips blanks and comments.
pub(super) fn skip(data: &[u8], mut i: usize) -> usize {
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
pub(super) fn past_text(data: &[u8], mut i: usize) -> usize {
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
pub(super) fn past_list(data: &[u8], mut i: usize) -> usize {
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

/// Reads a whole number and moves past it. `None` when there is none, or it is too large.
pub(super) fn whole(data: &[u8], i: &mut usize) -> Option<u32> {
    let mut n: Option<u32> = None;
    while let Some(d) = data.get(*i).filter(|c| c.is_ascii_digit()) {
        n = Some(n.unwrap_or(0).checked_mul(10)?.checked_add((d - b'0') as u32)?);
        *i += 1;
    }
    n
}
