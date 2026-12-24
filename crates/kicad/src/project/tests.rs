use super::*;
use ecad_model::mm;

fn project() -> Project {
    let json = r#"{
        "board": {"design_settings": {"rules": {"min_clearance": 0.1, "min_hole_to_hole": 0.25}}},
        "net_settings": {
            "classes": [
                {"name": "Default", "clearance": 0.2, "track_width": 0.25, "priority": 2147483647},
                {"name": "Slow", "track_width": 0.5, "clearance": 0.3, "priority": 2},
                {"name": "Fast", "track_width": 0.1, "priority": 1}
            ],
            "netclass_assignments": {"/CLK": ["Slow"], "/OLD": "Fast", "/NEW": ["Unknown"]},
            "netclass_patterns": [
                {"pattern": "/CL?", "netclass": "Fast"},
                {"pattern": "/D[0..3]", "netclass": "Fast"},
                {"pattern": "/USB_(P|N)", "netclass": "Slow"},
                {"pattern": "/a.b", "netclass": "Slow"}
            ]
        }
    }"#;
    Project::new(&serde_json::from_str(json).unwrap())
}

#[test]
fn nets_find_their_classes() {
    let mut p = project();
    let mut class = |net: &str| {
        let c = p.class_of(net) as usize;
        p.classes[c].name.to_string()
    };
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
        assert_eq!(class(net), want, "{net}");
    }
    let both = p.class_of("/CLK") as usize;
    let both = p.classes[both].clone();
    assert_eq!((both.track_width, both.clearance), (Some(mm(0.1)), Some(mm(0.3))));
    assert_eq!(p.classes[0].track_width, Some(mm(0.25)));
    assert_eq!(
        (p.limits.clearance, p.limits.hole_to_hole),
        (Some(mm(0.1)), Some(mm(0.25)))
    );
}

#[test]
fn a_net_without_a_board_has_its_class() {
    let mut classes = NetClasses(project());
    assert_eq!(classes.of("/D3").track_width, Some(mm(0.1)));
    assert_eq!(&*classes.of("/CLK").name, "Fast, Slow");
    // Without a project there is one class for all.
    let mut none = NetClasses::read(std::path::Path::new("/nowhere/at-all.kicad_pcb"));
    assert_eq!(&*none.of("/D3").name, "Default");
}

#[test]
fn a_huge_bus_is_not_written_out() {
    let mut out = Vec::new();
    bus_members("D[0..99999999999]", 0, &mut out);
    bus_members("{A{B C} ~{X}}", 0, &mut out);
    assert_eq!(out[0], "D[0..99999999999]");
    assert!(out.len() < 8);
}
