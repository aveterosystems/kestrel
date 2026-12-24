//! The parts list: one line for each kind of part.

use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerId};

use super::{csv, natural};
use crate::options::Options;

/// A column of the parts list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Column {
    /// The references of all parts of the kind.
    References,
    Quantity,
    Value,
    /// The footprint's name without its library.
    Footprint,
    Description,
    /// `DNF` for parts that are not fitted.
    DoNotFit,
    /// A property of the footprint, such as the maker's part number.
    Property(Arc<str>),
}

impl Column {
    /// What a list has unless something else is asked for.
    pub const USUAL: [Self; 5] = [
        Self::References,
        Self::Quantity,
        Self::Value,
        Self::Footprint,
        Self::DoNotFit,
    ];

    fn title(&self) -> &str {
        match self {
            Self::References => "References",
            Self::Quantity => "Quantity",
            Self::Value => "Value",
            Self::Footprint => "Footprint",
            Self::Description => "Description",
            Self::DoNotFit => "Do not fit",
            Self::Property(name) => name,
        }
    }

    /// What a part has here. Parts that differ in any column are of different kinds.
    fn of(&self, part: &Footprint, board: &Board) -> String {
        let text = match self {
            Self::References | Self::Quantity => "",
            Self::Value => part.value(),
            Self::Footprint => part.library.rsplit(':').next().unwrap_or(""),
            Self::Description => part.description.as_deref().unwrap_or(""),
            Self::DoNotFit if part.flags.do_not_fit => "DNF",
            Self::DoNotFit => "",
            Self::Property(name) => part.property(name).unwrap_or(""),
        };
        ecad_text::fill_in(text, LayerId(0), Some(part), board).text
    }
}

/// The list as a CSV file. Parts that are only on the board or marked as not to be bought are left out, and those
/// that are not fitted if the options say so.
pub(crate) fn list(board: &Board, options: &Options) -> String {
    let columns = &options.columns;
    let bought = |f: &&Arc<Footprint>| {
        !f.flags.not_in_bom && !f.flags.board_only && (options.list_not_fitted || !f.flags.do_not_fit)
    };
    let mut parts: Vec<(String, &Footprint)> = board
        .footprints
        .iter()
        .filter(bought)
        .map(|f| (ecad_text::fill_in(f.reference(), LayerId(0), Some(f), board).text, &**f))
        .collect();
    parts.sort_by(|a, b| natural(&a.0, &b.0));
    let mut kinds: Vec<(Vec<String>, Vec<String>)> = vec![];
    let mut places = std::collections::HashMap::new();
    for (reference, part) in parts {
        let mut kind: Vec<String> = columns.iter().map(|c| c.of(part, board)).collect();
        // A part that is not fitted is never counted with those that are, whatever the columns.
        kind.push(Column::DoNotFit.of(part, board));
        let place = *places.entry(kind.clone()).or_insert_with(|| {
            kinds.push((kind, vec![]));
            kinds.len() - 1
        });
        kinds[place].1.push(reference);
    }
    let rows = kinds.into_iter().map(|(kind, references)| {
        let fields = columns.iter().zip(kind).map(|(column, text)| match column {
            Column::References => references.join(", "),
            Column::Quantity => references.len().to_string(),
            _ => text,
        });
        fields.collect()
    });
    let head = columns.iter().map(|c| c.title().to_owned()).collect();
    csv::document(std::iter::once(head).chain(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Program;
    use ecad_model::{FootprintFlags, Placement, Property, Side};

    fn part(reference: &str, value: &str, maker: &str, do_not_fit: bool) -> Arc<Footprint> {
        let property = |name: &str, value: &str| Property {
            name: name.into(),
            value: value.into(),
            text: None,
        };
        Arc::new(Footprint {
            library: "Resistor_SMD:R_0402".into(),
            uuid: "".into(),
            place: Placement::default(),
            side: Side::Top,
            locked: false,
            properties: vec![
                property("Reference", reference),
                property("Value", value),
                property("MPN", maker),
            ],
            description: None,
            path: None,
            flags: FootprintFlags {
                do_not_fit,
                ..Default::default()
            },
            pads: vec![],
            shapes: vec![],
            texts: vec![],
            zones: vec![],
            models: vec![],
            net_ties: vec![],
            clearance: None,
            pad_join: None,
            template: None,
            src: None,
        })
    }

    #[test]
    fn parts_are_grouped_by_what_the_columns_show() {
        let parts = vec![
            part("R10", "10k", "A", false),
            part("R2", "10k", "B", false),
            part("R3", "10k", "B", true),
        ];
        let board = Board {
            footprints: Arc::new(parts),
            ..Default::default()
        };
        let program = Program {
            vendor: "V".into(),
            name: "N".into(),
            version: "1".into(),
        };
        let mut options = Options::new("parts", program);
        assert_eq!(
            list(&board, &options),
            "References,Quantity,Value,Footprint,\"Do not fit\"\n\"R2, R10\",2,10k,R_0402,\nR3,1,10k,R_0402,DNF\n"
        );
        options.columns = vec![Column::References, Column::Property("MPN".into())];
        assert_eq!(list(&board, &options), "References,MPN\nR2,B\nR3,B\nR10,A\n");
        options.list_not_fitted = false;
        assert_eq!(list(&board, &options), "References,MPN\nR2,B\nR10,A\n");
    }
}
