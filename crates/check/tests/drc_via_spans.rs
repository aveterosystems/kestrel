//! Vias between layers that the stack has no span for. KiCad has no such check to compare with.

mod sketch;

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind, Progress};
use ecad_model::{LayerId, ViaSpan};
use ecad_rules::ItemId;
use sketch::*;

#[test]
fn vias_without_a_span_are_found_once_the_spans_are_said() {
    let micro = "(via micro (at 10 0) (size 0.4) (drill 0.1) (layers \"F.Cu\" \"In1.Cu\") (net 1))";
    let blind = "(via blind (at 20 0) (size 0.8) (drill 0.3) (layers \"F.Cu\" \"In1.Cu\") (net 1))";
    let body = via(1, (0.0, 0.0), 0.8, 0.3) + micro + blind;
    let (mut board, settings) = Files::new("spans", &body, "", "", "[]").load();
    let mut checked = full(&board, &settings);
    let found = |checked: &Checked| -> Vec<(ItemId, String)> {
        let of_spans = checked.findings().into_iter().filter(|f| f.kind == Kind::ViaSpan);
        of_spans.map(|f| (f.items[0], f.note.unwrap().into())).collect()
    };
    assert_eq!(found(&checked), [], "nobody has said");
    let micro = ViaSpan {
        layers: (LayerId(0), LayerId(1)),
        is_micro: true,
    };
    board.spans = Arc::new(vec![board.through_span().unwrap(), micro]);
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(found(&checked), [(ItemId::Via(2), "F.Cu to In1.Cu".to_owned())]);
    board.spans = Arc::default();
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(found(&checked), []);
}
