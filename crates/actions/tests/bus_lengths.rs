//! Lines of a bus that are routed and then bent as far as its clock asks for.

mod common;

use std::sync::Arc;

use common::{board, of, take};
use ecad_actions::Draft;
use ecad_connect::Connectivity;
use ecad_model::*;
use serde_json::json;

/// The small board with a net in its middle that has 4 mm to go, and two others with 12 mm and more.
fn draft(names: [&str; 3]) -> Draft {
    let mut board = board();
    for (net, name) in Arc::make_mut(&mut board.nets)[1..].iter_mut().zip(names) {
        net.name = name.into();
    }
    for (part, nearer) in Arc::make_mut(&mut board.footprints).iter_mut().zip([4.0, -4.0]) {
        Arc::make_mut(part).pads[1].at.x = mm(nearer);
    }
    Draft::new(of(board)).unwrap()
}

fn apart(draft: &Draft) -> Nm {
    let joined = Connectivity::new(draft.board());
    assert_eq!(joined.nets_to_route([1, 2, 3].map(NetId)), []);
    let lengths = [1, 2, 3].map(|net| joined.length_of(NetId(net)).total());
    lengths.iter().max().unwrap() - lengths.iter().min().unwrap()
}

/// 50 ps are 7 to 9 mm on the outside of a board.
#[test]
fn a_clock_that_is_too_short_for_its_lines_is_bent_and_no_further_than_it_has_to() {
    let mut draft = draft(["SD_D0", "SD_CLK", "SD_CMD"]);
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(done.said.contains(" SD: 3 lines "), "{}", done.said);
    assert!(
        done.left.iter().all(|left| !left.contains("too short")),
        "{:?}",
        done.left
    );
    assert!((mm(6.0)..mm(9.0)).contains(&apart(&draft)), "{}", apart(&draft));
    draft.undo().unwrap();
    assert!(draft.board().tracks.is_empty(), "one step");
}

#[test]
fn nets_that_are_no_bus_are_left_as_short_as_they_are() {
    let mut draft = draft(["SD_D0", "LED", "SD_CMD"]);
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(!done.said.contains(" lines "), "{}", done.said);
    assert!(apart(&draft) > mm(9.0), "{}", apart(&draft));
}
