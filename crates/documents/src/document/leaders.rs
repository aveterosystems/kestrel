//! Rows of dots that lead from a name to its figure, as in a list of chapters.

/// Three dots in place of a long row of them. Only for a page that is given out, as `find` knows a list of chapters by
/// its dots.
pub(super) fn without_leaders(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('.') {
        let row = rest[start..]
            .find(|c| c != '.' && c != ' ')
            .unwrap_or(rest.len() - start);
        let row = rest[start..start + row].trim_end();
        out += &rest[..start];
        out += if row.matches('.').count() > 3 { "..." } else { row };
        rest = &rest[start + row.len()..];
    }
    out + rest
}
