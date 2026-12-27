//! The cells of a table that was copied out of a datasheet or a spreadsheet.
//!
//! Columns are set apart by tabs, `|`, `;`, two spaces or more, commas or single spaces: the first of these that every
//! line has.

/// The table as cells, by the first separator that every line has.
pub(crate) fn rows(text: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
        .collect();
    // Lines under the title of a table in Markdown.
    let rule = |line: &&str| !line.trim().chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '+'));
    let lines: Vec<&str> = lines.into_iter().filter(rule).collect();
    let all_have = |separator: &str| {
        // Tabs at the start stand for empty cells, spaces for nothing.
        let cells = |line: &&str| {
            if separator == "\t" {
                line.contains(separator)
            } else {
                line.trim().contains(separator)
            }
        };
        lines.iter().all(cells)
    };
    let separator = ["\t", "|", ";", "  ", ","]
        .into_iter()
        .find(|separator| all_have(separator));
    let cells = |line: &&str| -> Vec<String> {
        let line = match separator {
            Some("|") => line.trim().trim_matches('|'),
            // An empty first cell keeps its place.
            Some("\t") => line,
            _ => line.trim(),
        };
        let own = |cell: &str| cell.trim().trim_matches('"').trim().to_owned();
        match separator {
            Some("  ") => line
                .split("  ")
                .filter(|cell| !cell.trim().is_empty())
                .map(own)
                .collect(),
            Some(separator) => line.split(separator).map(own).collect(),
            None => line.split_whitespace().map(own).collect(),
        }
    };
    lines.iter().map(cells).collect()
}
