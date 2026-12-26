//! Copying the records of another STEP file, such as a part's model, under numbers of the file being written, and
//! finding the shapes at the top of its assembly, which are what gets placed.

use std::collections::HashSet;

use super::records::Records;
use crate::file::File;
use crate::model::Error;

/// A product of a copied file that no other product of it is part of: what places it, and its shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Root {
    pub definition: u32,
    pub shape: u32,
}

/// Copies every record of the file's data and gives the products at the top of it, under their new numbers.
pub(super) fn copy(records: &mut Records, data: &[u8]) -> Result<Vec<Root>, Error> {
    let start = &data[..data.len().min(256)];
    if !start.windows(12).any(|w| w == b"ISO-10303-21") {
        return Err(Error::WrongKind);
    }
    let file = File::new(data);
    let roots = roots(&file);
    if roots.is_empty() {
        return Err(Error::Empty);
    }
    let body = data.windows(5).position(|w| w == b"DATA;").map_or(0, |p| p + 5);
    let offset = records.take(0) - 1;
    let (text, highest) = renumbered(&data[body..], offset);
    records.take(highest);
    records.text.push_str(&text);
    if !text.ends_with('\n') {
        records.text.push('\n');
    }
    let moved = |r: Root| Root {
        definition: r.definition + offset,
        shape: r.shape + offset,
    };
    Ok(roots.into_iter().map(moved).collect())
}

/// Product definitions that no assembly holds, and the shape each has.
fn roots(file: &File) -> Vec<Root> {
    let held: HashSet<u32> = file
        .all(|n| n == "NEXT_ASSEMBLY_USAGE_OCCURRENCE")
        .into_iter()
        .filter_map(|id| file.get(id, "NEXT_ASSEMBLY_USAGE_OCCURRENCE")?.get(4)?.id())
        .collect();
    let definitions = file.all(|n| n == "PRODUCT_DEFINITION");
    let shapes = file.all(|n| n == "PRODUCT_DEFINITION_SHAPE");
    let links = file.all(|n| n == "SHAPE_DEFINITION_REPRESENTATION");
    let of = |id: u32, name: &str, at: usize| file.get(id, name).and_then(|v| v.get(at)?.id());
    let mut out = vec![];
    for definition in definitions.into_iter().filter(|d| !held.contains(d)) {
        let shape_of = shapes
            .iter()
            .find(|s| of(**s, "PRODUCT_DEFINITION_SHAPE", 2) == Some(definition));
        let shape = shape_of.and_then(|s| {
            let link = links
                .iter()
                .find(|l| of(**l, "SHAPE_DEFINITION_REPRESENTATION", 0) == Some(*s))?;
            of(*link, "SHAPE_DEFINITION_REPRESENTATION", 1)
        });
        out.extend(shape.map(|shape| Root { definition, shape }));
    }
    out
}

/// The data section up to its end, with `offset` added to every record number outside texts and comments, and the
/// highest number it had.
fn renumbered(data: &[u8], offset: u32) -> (String, u32) {
    let mut out = Vec::with_capacity(data.len() + data.len() / 8);
    let mut highest = 0;
    let mut i = 0;
    while i < data.len() {
        match data[i] {
            b'\'' => {
                let end = past_text(data, i);
                out.extend_from_slice(&data[i..end]);
                i = end;
            }
            b'/' if data.get(i + 1) == Some(&b'*') => {
                let end = data[i + 2..]
                    .windows(2)
                    .position(|w| w == b"*/")
                    .map_or(data.len(), |p| i + p + 4);
                i = end;
            }
            b'#' => {
                let digits = data[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
                let number = std::str::from_utf8(&data[i + 1..i + 1 + digits])
                    .ok()
                    .and_then(|n| n.parse::<u32>().ok());
                match number {
                    Some(n) => {
                        highest = highest.max(n);
                        out.extend_from_slice(format!("#{}", n + offset).as_bytes());
                    }
                    None => out.extend_from_slice(&data[i..i + 1 + digits]),
                }
                i += 1 + digits;
            }
            b'E' if data[i..].starts_with(b"ENDSEC;") => break,
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    (String::from_utf8_lossy(&out).into_owned(), highest)
}

/// Where a text that starts at `i` ends. Two quotes in a row are one inside it.
fn past_text(data: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < data.len() {
        if data[i] == b'\'' {
            if data.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    data.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &[u8] = b"ISO-10303-21;\nHEADER;FILE_NAME('#9 ENDSEC;');ENDSEC;\nDATA;\n\
        #1=PRODUCT_DEFINITION('design','',#2,#3);\n#4=PRODUCT_DEFINITION_SHAPE('','',#1);\n\
        #5=SHAPE_DEFINITION_REPRESENTATION(#4,#6);\n#6=SHAPE_REPRESENTATION('it''s #7; ENDSEC;',(#7),#8);\n\
        /* #99 */#10=PRODUCT_DEFINITION('design','',#2,#3);\n\
        #11=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','a','',#1,#10,$);\nENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn records_are_renumbered_and_the_top_product_found() {
        let mut records = Records::new();
        records.take(100);
        let roots = copy(&mut records, MODEL).unwrap();
        assert_eq!(
            roots,
            [Root {
                definition: 101,
                shape: 106
            }]
        );
        assert!(
            records
                .text
                .contains("#106=SHAPE_REPRESENTATION('it''s #7; ENDSEC;',(#107),#108);")
        );
        assert!(
            records
                .text
                .contains("#111=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','a','',#101,#110,$);")
        );
        assert!(!records.text.contains("#199") && !records.text.contains("ENDSEC;\n"));
        assert_eq!(records.take(0), 112);
    }

    #[test]
    fn a_file_without_products_is_refused() {
        let mut records = Records::new();
        assert_eq!(copy(&mut records, b"nothing"), Err(Error::WrongKind));
        let bare = b"ISO-10303-21;\nDATA;\n#1=CARTESIAN_POINT('',(0.,0.,0.));\nENDSEC;\n";
        assert_eq!(copy(&mut records, bare), Err(Error::Empty));
    }
}
