//! Rows of texts as a CSV file.

/// Every row on a line of its own, with each field in quotes unless it is a plain number or word.
pub(super) fn document(rows: impl IntoIterator<Item = Vec<String>>) -> String {
    let mut out = String::new();
    for row in rows {
        let fields: Vec<String> = row.iter().map(|f| field(f)).collect();
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

fn field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r', ';', ' ']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_and_commas_stay_in_their_field() {
        let rows = [vec!["R1, R2".to_owned(), "0.1\" pitch".to_owned(), "10k".to_owned()]];
        assert_eq!(document(rows), "\"R1, R2\",\"0.1\"\" pitch\",10k\n");
    }
}
