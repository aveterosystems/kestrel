//! Signals that run through parts in series.

mod common;

use std::sync::Arc;

use common::sketch::*;
use ecad_connect::signals;
use ecad_model::*;

fn named(reference: &str, nets: &[u32]) -> Arc<Footprint> {
    let mut footprint = part((0.0, 0.0), nets.iter().map(|&n| pad(n, (0.0, 0.0))).collect());
    footprint.properties.push(Property {
        name: "Reference".into(),
        value: reference.into(),
        text: None,
    });
    Arc::new(footprint)
}

#[test]
fn parts_in_series_join_nets_but_those_to_a_supply_do_not() {
    let mut board = board(2, 6);
    // 1 runs through R1 to 2 and through C1 to 3. R2 pulls 2 up to the supply 5. U1 is no part in series,
    // and FB10 has both ends on one net.
    board.footprints = Arc::new(vec![
        named("R1", &[1, 2]),
        named("C1", &[3, 2]),
        named("R2", &[2, 5]),
        named("U1", &[1, 4]),
        named("FB10", &[4, 4]),
        named("R3", &[0, 4]),
    ]);
    let found = signals(&board, |n| n == NetId(5));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].nets, vec![NetId(1), NetId(2), NetId(3)]);
    assert_eq!(found[0].parts, vec![0, 1]);
}
