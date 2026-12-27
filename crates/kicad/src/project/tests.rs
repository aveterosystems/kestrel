use super::*;
use ecad_model::mm;

#[test]
fn a_project_says_what_is_in_its_classes_and_what_colours_there_are() {
    let json = r#"{
        "board": {"design_settings": {"rules": {"min_clearance": 0.1, "min_hole_to_hole": 0.25}}},
        "net_settings": {
            "classes": [
                {"name": "Default", "clearance": 0.2, "track_width": 0.25, "priority": 2147483647},
                {"name": "Slow", "track_width": 0.5, "priority": 2, "pcb_color": "rgba(0, 0, 0, 0.000)"},
                {"name": "Fast", "track_width": 0.1, "priority": 1, "pcb_color": "rgb(1, 2, 3)"}
            ],
            "meta": {"version": 5},
            "net_colors": {"/CLK": "rgb(255, 0, 0)"},
            "netclass_assignments": {"/CLK": ["Slow"], "/OLD": "Fast"},
            "netclass_patterns": [{"pattern": "/CL?", "netclass": "Fast"}]
        }
    }"#;
    let project = Project::new(&serde_json::from_str(json).unwrap());
    let limits = &project.limits;
    assert_eq!((limits.clearance, limits.hole_to_hole), (Some(mm(0.1)), Some(mm(0.25))));
    let nets = &project.nets;
    assert_eq!(nets.classes[0].values.track_width, Some(mm(0.25)));
    assert_eq!(nets.class("Slow").unwrap().board_colour, None);
    assert_eq!(nets.class("Fast").unwrap().board_colour, Some(0x010203));
    assert_eq!(nets.board_colour("/CLK", "Fast, Slow"), Some(0xff0000));
    assert_eq!(nets.board_colour("/CLA", "Slow, Fast"), Some(0x010203));
    let mut classes = ecad_model::NetClasses::new(Arc::new(project.nets));
    assert_eq!(&*classes.of("/CLK").name, "Fast, Slow");
    assert_eq!(&*classes.of("/OLD").name, "Fast");
}

#[test]
fn an_older_project_lists_nets_in_their_classes_and_orders_them_by_place() {
    let json = r#"{"net_settings": {
        "classes": [
            {"name": "Default"},
            {"name": "B", "nets": ["/~RD", "/X*"], "priority": 7},
            {"name": "A", "nets": ["/~RD"], "priority": 3}
        ],
        "meta": {"version": 0},
        "netclass_patterns": [{"pattern": "*", "netclass": "A"}]
    }}"#;
    let project = Project::new(&serde_json::from_str(json).unwrap());
    let mut classes = ecad_model::NetClasses::new(Arc::new(project.nets));
    assert_eq!(&*classes.of("/~{RD}").name, "B, A");
    assert_eq!(&*classes.of("/X1").name, "B");
    assert_eq!(&*classes.of("/Y").name, "Default");
}

#[test]
fn without_a_project_there_is_one_class_for_all() {
    let none = ProjectRules::read(Path::new("/nowhere/at-all.kicad_pcb"));
    assert_eq!(*none.nets, NetSettings::default());
}
