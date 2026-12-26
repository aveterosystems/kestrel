//! What has to be done to holes that no file says, or only a comment in it, so that somebody has to tell the
//! maker.

use ecad_model::{Board, Cover};

/// Each kind of work and how many holes it is for, in plain words.
pub(crate) fn untold(board: &Board) -> Vec<String> {
    let any = |sides: [Option<bool>; 2]| sides.contains(&Some(true));
    type Asks<'a> = &'a dyn Fn(&Cover) -> bool;
    let work: [(&str, Asks); 4] = [
        ("filled", &|cover| cover.filled == Some(true)),
        ("capped", &|cover| cover.capped == Some(true)),
        ("plugged", &|cover| any(cover.plugged)),
        ("covered over their mask", &|cover| any(cover.covered)),
    ];
    let count = |asks: Asks| board.vias.iter().filter(|via| asks(&via.cover.or(board.cover))).count();
    let closed = work.into_iter().map(|(done, asks)| ("via", count(asks), done));
    let pads = board.footprints.iter().flat_map(|part| &part.pads);
    let machined = board.vias.iter().map(|via| &via.machining);
    let machined = machined.chain(pads.map(|pad| &pad.machining));
    let recess = machined
        .flatten()
        .filter(|m| m.recesses.iter().any(Option::is_some))
        .count();
    closed
        .chain([("hole", recess, "counterbored or countersunk")])
        .filter(|(_, count, _)| *count > 0)
        .map(|(hole, count, done)| match count {
            1 => format!("1 {hole} needs to be {done}"),
            _ => format!("{count} {hole}s need to be {done}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Machining, Recess, Via};

    use super::*;

    #[test]
    fn wide_mouths_are_told() {
        let recess = Recess {
            width: 1000,
            depth: 100,
            cone: None,
        };
        let machining = Machining {
            recesses: [None, Some(recess)],
            ..Machining::default()
        };
        let via = Via {
            machining: Some(machining.into()),
            ..Via::default()
        };
        let board = Board {
            vias: Arc::new(vec![via, Via::default()]),
            ..Board::default()
        };
        assert_eq!(untold(&board), ["1 hole needs to be counterbored or countersunk"]);
    }

    #[test]
    fn a_via_goes_by_the_board_where_it_says_nothing_itself() {
        let via = |filled, plugged| Via {
            cover: Cover {
                filled,
                plugged: [None, plugged],
                ..Cover::default()
            },
            ..Via::default()
        };
        let board = Board {
            cover: Cover {
                filled: Some(true),
                ..Cover::default()
            },
            vias: Arc::new(vec![
                via(None, None),
                via(Some(true), Some(true)),
                via(Some(false), None),
            ]),
            ..Board::default()
        };
        assert_eq!(
            untold(&board),
            ["2 vias need to be filled", "1 via needs to be plugged"]
        );
        assert!(untold(&Board::default()).is_empty());
    }
}
