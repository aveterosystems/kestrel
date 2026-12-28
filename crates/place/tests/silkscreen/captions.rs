//! Where captions go: beside what they are about, in line along connectors, and before the names of parts.

use std::sync::Arc;

use ecad_edit::Command;
use ecad_model::*;
use ecad_place::{Caption, Captions, Names, Says, place_names};

use crate::board::{SILK, change_text, findings, resistors, rules, text};
use crate::made::{change, put};

/// A connector with four pins 2.54 mm apart in the middle of a board, and a resistor far from it.
fn with_connector() -> Board {
    let mut board = resistors((40.0, 30.0), &[(20.0, 15.0), (6.0, 24.0)]);
    change(&mut board, 0, |f| {
        let pad = f.pads[0].clone();
        let pin = |n: i64| Pad {
            number: (n + 1).to_string().into(),
            at: Point::new(mm(2.54) * n, 0),
            ..pad.clone()
        };
        f.pads = (0..4).map(pin).collect();
        f.properties[0].value = "J1".into();
        f.properties[0].text.as_mut().unwrap().text = "J1".into();
    });
    board
}

fn caption(part: Option<u32>, says: Says) -> Caption {
    Caption {
        part,
        says,
        height: mm(1.0),
        layers: vec![SILK],
        now: Vec::new(),
    }
}

fn pins(words: &[&str]) -> Says {
    let each = words
        .iter()
        .enumerate()
        .map(|(n, &word)| (n as u32, word.into()))
        .collect();
    let listed = words.iter().enumerate().map(|(n, word)| format!("{} {word}", n + 1));
    let listed = listed.collect::<Vec<_>>().join("\n");
    Says::Pins {
        each,
        titled: format!("J1\n{listed}").into(),
        listed: listed.into(),
    }
}

/// Places the captions and all names, and puts them on the board. The checks can't find more than before.
fn place(board: &Board, captions: &[Caption]) -> (Names, Board) {
    let settings = DesignSettings::default();
    let captions = Captions {
        all: captions,
        replaced: &[],
    };
    let names = place_names(&rules(board, &settings), None, captions, &|| true).unwrap();
    let after = Command::PlaceNames(names.places.clone()).on(board).unwrap().board;
    let after = Command::HideNames(names.hidden.clone()).on(&after).unwrap().board;
    let add = names.captions.concat().into_iter().map(|text| (text, 1)).collect();
    let after = Command::Mark {
        remove: Vec::new(),
        add,
    }
    .on(&after)
    .unwrap()
    .board;
    assert!(findings(&after, &settings) <= findings(board, &settings));
    (names, after)
}

#[test]
fn the_texts_of_pins_stand_in_one_line_each_at_its_pin() {
    for turned in [0.0, 90.0] {
        let mut board = with_connector();
        change(&mut board, 0, |f| f.place.angle = turned);
        let says = ["COM", "NO", "NC", "LONG_NAME"];
        let (names, _) = place(&board, &[caption(Some(0), pins(&says))]);
        let texts = &names.captions[0];
        assert_eq!(texts.iter().map(|text| &*text.text).collect::<Vec<_>>(), says);
        let f = &board.footprints[0];
        for (text, pad) in texts.iter().zip(&f.pads) {
            let (at, first) = (f.place.apply(pad.at), texts[0].at);
            let (along, across) = match turned {
                0.0 => (text.at.x - at.x, text.at.y - first.y),
                _ => (text.at.y - at.y, text.at.x - first.x),
            };
            assert_eq!((along, across), (0, 0), "{turned}: {text:?}");
        }
        assert_ne!(texts[0].angle, turned, "read away from the connector");
    }
}

#[test]
fn a_row_goes_to_the_free_side_and_becomes_a_list_when_neither_is() {
    let mut board = with_connector();
    put(&mut board, 0, 16.0, 2.0);
    let row = caption(Some(0), pins(&["COM", "NO", "NC", "GND"]));
    let (names, _) = place(&board, std::slice::from_ref(&row));
    assert!(names.captions[0].iter().all(|text| text.at.y > mm(2.0)));
    // Too low for a row on either side.
    let mut board = resistors((40.0, 5.0), &[(2.0, 2.0), (30.0, 2.5)]);
    change(&mut board, 0, |f| f.pads = with_connector().footprints[0].pads.clone());
    let (names, _) = place(
        &board,
        &[Caption {
            says: pins(&["COMMON", "OPEN"]),
            ..row
        }],
    );
    assert_eq!(names.captions[0].len(), 1);
    assert_eq!(&*names.captions[0][0].text, "1 COMMON\n2 OPEN");
}

#[test]
fn pins_that_are_close_together_get_a_row_of_small_letters() {
    let mut board = with_connector();
    change(&mut board, 0, |f| {
        for (n, pad) in (0..).zip(&mut f.pads) {
            pad.at.x = mm(1.0) * n;
            pad.size = (mm(0.6), mm(1.5));
        }
    });
    let (names, _) = place(&board, &[caption(Some(0), pins(&["GND", "+3V3", "SDA", "SCL"]))]);
    let texts = &names.captions[0];
    assert_eq!(texts.len(), 4);
    assert!(
        texts
            .iter()
            .all(|text| text.at.y == texts[0].at.y && text.angle == 90.0)
    );
}

#[test]
fn the_texts_of_a_row_do_not_run_together() {
    // Letters of 0.8 mm fit between the pins one after the other, but with no more than 0.3 mm between two words.
    let mut board = resistors((20.0, 4.0), &[(4.0, 1.5), (17.0, 2.0)]);
    change(&mut board, 0, |f| f.pads = with_connector().footprints[0].pads.clone());
    let (names, _) = place(&board, &[caption(Some(0), pins(&["SCL", "SDA", "+5V", "GND"]))]);
    let texts = &names.captions[0];
    assert!(texts.len() < 4 || !is_level(texts), "{texts:?}");
}

fn is_level(texts: &[Text]) -> bool {
    texts.iter().all(|text| text.angle == 0.0 && text.at.y == texts[0].at.y)
}

#[test]
fn a_row_that_runs_together_does_not_stay() {
    let board = with_connector();
    let words = ["SCL", "SDA", "+5V", "GND"];
    let short = caption(Some(0), pins(&["A", "B", "C", "D"]));
    let mut now = place(&board, &[short]).0.captions.remove(0);
    now.iter_mut()
        .zip(words)
        .for_each(|(text, word)| text.text = word.into());
    assert!(is_level(&now));
    let row = caption(Some(0), pins(&words));
    let (names, _) = place(&board, &[Caption { now, ..row }]);
    assert!(
        names.captions[0].len() == 4 && !is_level(&names.captions[0]),
        "{names:?}"
    );
}

#[test]
fn a_caption_comes_before_the_name_of_its_part() {
    // Room for one of the two beside the part.
    let board = resistors((9.0, 3.4), &[(2.0, 1.7)]);
    let (names, after) = place(&board, &[caption(Some(0), Says::Words("POWER".into()))]);
    assert_eq!(names.captions[0].len(), 1);
    assert!(names.hidden == [0] || text(&after, 0).at.distance(names.captions[0][0].at) > 1e6);
}

#[test]
fn a_caption_without_room_is_left_out() {
    let board = resistors((3.2, 1.8), &[(1.5, 0.8)]);
    let (names, _) = place(&board, &[caption(Some(0), Says::Words("EMERGENCY STOP".into()))]);
    assert_eq!((names.captions, names.no_room), (vec![vec![]], vec![0]));
}

#[test]
fn placing_again_changes_nothing() {
    let board = with_connector();
    let mut captions = vec![
        caption(Some(0), pins(&["COM", "NO", "NC", "GND"])),
        caption(Some(0), Says::Words("RELAY 1".into())),
        caption(None, Says::Words("Relay board\nRev A".into())),
    ];
    let (names, after) = place(&board, &captions);
    let first = names.captions;
    assert!(first.iter().all(|texts| !texts.is_empty()));
    for (caption, now) in captions.iter_mut().zip(&first) {
        caption.now = now.clone();
    }
    let gone: Vec<u32> = (0..after.texts.len() as u32).collect();
    let captions = Captions {
        all: &captions,
        replaced: &gone,
    };
    let names = place_names(&rules(&after, &DesignSettings::default()), None, captions, &|| true).unwrap();
    assert_eq!((names.captions, names.places), (first, vec![]));
}

#[test]
fn a_row_follows_its_connector() {
    let mut board = with_connector();
    let row = caption(Some(0), pins(&["COM", "NO", "NC", "GND"]));
    let now = place(&board, std::slice::from_ref(&row)).0.captions.remove(0);
    put(&mut board, 0, 22.0, 15.0);
    let (names, _) = place(
        &board,
        &[Caption {
            now: now.clone(),
            ..row
        }],
    );
    assert_eq!(names.captions[0][0].at.x - now[0].at.x, mm(2.0));
}

#[test]
fn captions_keep_off_vias_where_there_is_room() {
    let mut board = with_connector();
    let row = caption(Some(0), pins(&["COM", "NO", "NC", "GND"]));
    let texts = place(&board, std::slice::from_ref(&row)).0.captions.remove(0);
    let via = Via {
        at: texts[1].at,
        size: mm(0.6),
        others: Vec::new(),
        drill: mm(0.3),
        machining: None,
        kind: ViaKind::Through,
        span: (LayerId(0), LayerId(1)),
        pads: [LayerId(0), LayerId(1)].into_iter().collect(),
        net: NetId::NONE,
        free: false,
        cover: Cover::default(),
        teardrop: Teardrop::default(),
        locked: false,
        src: None,
    };
    board.vias = Arc::new(vec![via]);
    let moved = place(&board, &[row]).0.captions.remove(0);
    assert!(
        (texts[1].at.y > mm(15.0)) != (moved[1].at.y > mm(15.0)),
        "to the other side"
    );
}

#[test]
fn letters_get_smaller_down_to_the_least_only_where_they_must() {
    let board = resistors((9.0, 2.6), &[(2.0, 1.3)]);
    let (names, _) = place(
        &board,
        &[Caption {
            height: mm(2.0),
            ..caption(Some(0), Says::Words("ON".into()))
        }],
    );
    let height = names.captions[0][0].style.size.1;
    assert!((mm(0.8)..mm(2.0)).contains(&height), "{height}");
    let mut board = with_connector();
    change_text(&mut board, 0, |text| text.visible = false);
    let (names, _) = place(
        &board,
        &[Caption {
            height: mm(2.0),
            ..caption(Some(0), Says::Words("ON".into()))
        }],
    );
    assert_eq!(names.captions[0][0].style.size.1, mm(2.0));
}
