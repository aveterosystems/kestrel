use super::patterns::bus_members;
use super::*;
use crate::{Net, mm};

fn settings() -> NetSettings {
    let class = |name: &str, priority, clearance, track_width| {
        let values = NetClass {
            name: name.into(),
            clearance,
            track_width,
            ..Default::default()
        };
        ClassSettings::new(values, priority)
    };
    let given = |pattern: &str, class: &str| ClassPattern {
        pattern: pattern.into(),
        class: class.into(),
    };
    let mut settings = NetSettings {
        patterns: vec![
            given("/CL?", "Fast"),
            given("/D[0..3]", "Fast"),
            given("/USB_(P|N)", "Slow"),
            given("/a.b", "Slow"),
            given("/ONE", "Slow"),
        ],
        assigned: [("/CLK", "Slow"), ("/OLD", "Fast"), ("/NEW", "Unknown")]
            .map(|(net, class)| (net.into(), vec![class.into()]))
            .into(),
        ..Default::default()
    };
    settings.classes[0].values.track_width = Some(mm(0.25));
    settings.classes.push(class("Slow", 2, Some(mm(0.3)), Some(mm(0.5))));
    settings.classes.push(class("Fast", 1, None, Some(mm(0.1))));
    settings
}

#[test]
fn nets_find_their_classes() {
    let mut classes = NetClasses::new(Arc::new(settings()));
    for (net, want) in [
        ("", "Default"),
        ("/D3", "Fast"),
        ("/D4", "Default"),
        ("/USB_P", "Slow"),
        ("/USB_PN", "Default"),
        ("X/USB_P", "Default"),
        ("/axb", "Slow"),
        ("/OLD", "Fast"),
        ("/NEW", "Unknown"),
        ("/CLK", "Fast, Slow"),
    ] {
        assert_eq!(&*classes.of(net).name, want, "{net}");
    }
    let both = classes.of("/CLK");
    assert_eq!((both.track_width, both.clearance), (Some(mm(0.1)), Some(mm(0.3))));
}

#[test]
fn a_net_knows_what_puts_it_in_a_class() {
    let classes = NetClasses::new(Arc::new(settings()));
    let why = |net| -> Vec<Why> { classes.members_of(net).into_iter().map(|m| m.why).collect() };
    assert_eq!(why("/CLK"), [Why::Label, Why::Pattern("/CL?".into())]);
    assert_eq!(why("/D1"), [Why::Pattern("/D[0..3]".into())]);
    assert_eq!(why("/ONE"), [Why::Name]);
    assert_eq!(why("/TWO"), []);
}

#[test]
fn the_nets_of_a_board_follow_its_settings() {
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    let mut board = Board {
        nets: Arc::new(vec![net(""), net("/CLK"), net("/D0")]),
        net_settings: Arc::new(settings()),
        ..Default::default()
    };
    board.settle_classes();
    let class = |board: &Board, n: usize| board.classes[board.nets[n].class as usize].name.clone();
    assert_eq!(
        [0, 1, 2].map(|n| class(&board, n)),
        ["Default", "Fast, Slow", "Fast"].map(Arc::from)
    );
    Arc::make_mut(&mut board.net_settings).patterns.clear();
    board.settle_classes();
    assert_eq!(
        [0, 1, 2].map(|n| class(&board, n)),
        ["Default", "Slow", "Default"].map(Arc::from)
    );
    assert_eq!(board.classes.len(), 3);
}

#[test]
fn a_net_has_its_own_colour_or_that_of_the_first_class_with_one() {
    let mut settings = settings();
    assert!(!settings.has_colours());
    settings.classes[0].board_colour = Some(1);
    settings.classes[1].board_colour = Some(2);
    settings.classes[1].sheet_colour = Some(3);
    settings.colours.insert("/D0".into(), 4);
    assert!(settings.has_colours());
    assert_eq!(settings.board_colour("/D0", "Fast"), Some(4));
    assert_eq!(settings.board_colour("/D1", "Fast"), None);
    assert_eq!(settings.board_colour("/CLK", "Fast, Slow"), Some(2));
    assert_eq!(settings.sheet_colour("/CLK", "Fast, Slow"), Some(3));
    assert_eq!(settings.board_colour("/X", "Default"), None);
}

#[test]
fn a_huge_bus_is_not_written_out() {
    let mut out = Vec::new();
    bus_members("D[0..99999999999]", 0, &mut out);
    bus_members("{A{B C} ~{X}}", 0, &mut out);
    assert_eq!(out[0], "D[0..99999999999]");
    assert!(out.len() < 8);
}
