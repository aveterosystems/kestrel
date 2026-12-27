//! Boards built as the stackups that makers sell.

mod common;

use common::*;
use ecad_edit::*;
use ecad_kicad::{LoadedBoard, new_project, relayer};
use ecad_model::*;

fn wish(copper_layers: usize, thickness: Nm) -> StackWish {
    StackWish {
        copper_layers,
        thickness,
        copper: (None, None),
    }
}

fn plan(board: &Board, name: &str) -> Result<Relayered, Error> {
    let standard = STANDARDS.iter().find(|one| one.name == name).unwrap();
    let wish = wish(standard.copper_layers(), standard.thickness);
    restack(board, standard, &wish, &None)
}

fn built(loaded: &LoadedBoard, plan: &Relayered) -> LoadedBoard {
    relayer(
        loaded,
        &loaded.board,
        &plan.copper,
        &plan.sheets,
        "a.kicad_pcb".as_ref(),
    )
    .unwrap()
}

/// An empty board, as a new project has it.
fn empty() -> (Folder, LoadedBoard) {
    let folder = Folder::new("standards");
    let project = new_project(&folder.0.join("a")).unwrap();
    let board = load(&project.with_extension("kicad_pcb"));
    (folder, board)
}

#[test]
fn the_figures_add_up_to_what_the_maker_sells() {
    for one in &STANDARDS {
        let copper = 2 * one.copper.0 + (one.copper_layers() as Nm - 2) * one.copper.1;
        let all = copper + one.insulation().map(|sheet| sheet.thickness).sum::<Nm>();
        assert!((all - one.thickness).abs() * 20 <= one.thickness, "{}: {all}", one.name);
        assert_eq!(one.insulation().count(), one.copper_layers() - 1, "{}", one.name);
        assert_eq!(StackWish::default().copper, (None, None));
        let found = Standard::closest(&wish(one.copper_layers(), one.thickness), None).unwrap();
        assert_eq!(
            (found.copper_layers(), found.thickness),
            (one.copper_layers(), one.thickness)
        );
    }
}

#[test]
fn the_closest_stackup_is_taken_and_none_that_is_far_off() {
    let name = |wish: &StackWish| Standard::closest(wish, None).map(|one| one.name);
    assert_eq!(name(&wish(4, 1_600_000)), Some("JLC04161H-7628"));
    let copper = (None, Some(35_000));
    let thick_inside = StackWish {
        copper,
        ..wish(4, 1_600_000)
    };
    assert_eq!(name(&thick_inside), Some("Multi-CB 4L-01"));
    // Ten per cent either way is what a maker holds a thickness to.
    assert_eq!(name(&wish(4, 1_100_000)), Some("Multi-CB 4L-02"));
    assert_eq!(name(&wish(4, 1_200_000)), None);
    assert_eq!(name(&wish(8, 1_600_000)), Some("Multi-CB 8L-01"));
    assert_eq!(
        name(&wish(2, 800_000)),
        Some("OSH Park 2-layer"),
        "its core comes in any thickness"
    );
    assert_eq!(name(&wish(3, 1_600_000)), None);
}

#[test]
fn every_stackup_is_read_back_from_the_file_as_it_was_built() {
    let (folder, empty) = empty();
    // The same file as made elsewhere, without a stack.
    let mut tree = empty.tree.clone();
    let stack = empty
        .tree
        .root()
        .get("setup")
        .and_then(|setup| setup.get("stackup"))
        .unwrap();
    tree.remove(stack.id()).unwrap();
    let path = folder.0.join("bare.kicad_pcb");
    std::fs::write(&path, tree.to_bytes()).unwrap();
    let bare = load(&path);
    assert!(bare.board.stackup.is_empty());
    for (loaded, one) in [&empty, &bare]
        .into_iter()
        .flat_map(|board| STANDARDS.iter().map(move |one| (board, one)))
    {
        let plan = plan(&loaded.board, one.name).unwrap();
        let new = built(loaded, &plan).board;
        assert_eq!(
            *new.stackup,
            plan.sheets.iter().map(|sheet| sheet.0.clone()).collect::<Vec<_>>()
        );
        let copper = new.copper().map(|layer| new.layers[usize::from(layer.0)].clone());
        assert!(
            copper.eq(plan.copper.iter().map(|copper| copper.0.clone())),
            "{}",
            one.name
        );
        assert_eq!(new.copper().count(), one.copper_layers());
        assert!(is_symmetric(&new.stackup), "{}", one.name);
        assert_eq!(
            new.thickness,
            new.stackup.iter().map(|sheet| sheet.thickness).sum::<Nm>()
        );
        // A plane beside each outer layer, and no two of the names alike.
        let uses: Vec<_> = plan.copper.iter().map(|copper| copper.0.kind).collect();
        let plane = LayerKind::Copper(CopperUse::Power);
        assert!(uses.len() == 2 || uses[1] == plane && uses[uses.len() - 2] == plane);
        let mut names: Vec<_> = new.stackup.iter().map(|sheet| sheet.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), new.stackup.len());
    }
}

#[test]
fn copper_thickness_and_use_are_as_asked() {
    let (_folder, empty) = empty();
    let one = |copper_layers, thickness, copper, uses| {
        let wish = StackWish {
            copper,
            ..wish(copper_layers, thickness)
        };
        restack(&empty.board, Standard::closest(&wish, None).unwrap(), &wish, &uses)
    };
    let uses = vec![CopperUse::Mixed, CopperUse::Signal];
    let plan = one(4, 1_600_000, (Some(70_000), None), Some(uses.clone())).unwrap();
    let copper = plan.sheets.iter().filter(|s| matches!(s.0.kind, StackKind::Copper(_)));
    assert_eq!(
        copper.map(|s| s.0.thickness).collect::<Vec<_>>(),
        [70_000, 15_200, 15_200, 70_000]
    );
    let is = plan.copper[1..3].iter().map(|copper| copper.0.kind);
    assert!(is.eq(uses.into_iter().map(LayerKind::Copper)));

    let thin = one(2, 800_000, (None, None), None).unwrap();
    assert_eq!(thin.sheets.iter().map(|s| s.0.thickness).sum::<Nm>(), 800_000);
    assert!(one(2, 100_000, (None, None), None).is_err() && one(2, 9_000_000, (None, None), None).is_err());
}

#[test]
fn what_is_on_the_board_goes_along_and_layers_with_vias_stay() {
    let (_folder, empty) = empty();
    let four = built(&empty, &plan(&empty.board, "Multi-CB 4L-01").unwrap());
    let track = |layer| {
        New::Track(Track {
            shape: TrackShape::Line {
                start: Point::new(0, 0),
                end: Point::new(MM, 0),
            },
            width: MM / 5,
            layer: LayerId(layer),
            net: NetId::NONE,
            src: None,
            locked: false,
        })
    };
    let drawn = Command::Add(vec![track(0), track(2), track(3)])
        .on(&four.board)
        .unwrap()
        .board;
    let six = plan(&drawn, "JLC06161H-3313").unwrap();
    let six = relayer(&four, &drawn, &six.copper, &six.sheets, "a.kicad_pcb".as_ref()).unwrap();
    let on = |board: &Board| board.tracks.iter().map(|track| track.layer.0).collect::<Vec<_>>();
    assert_eq!(on(&six.board), [0, 4, 5], "from the bottom as before");
    assert_eq!(what_is_on(&drawn, &layers_that_go(&drawn, 2)), ["1 track"]);
    assert_eq!(what_is_on(&six.board, &layers_that_go(&six.board, 4)), [""; 0]);

    let mut blind = drawn.clone();
    let via = Via {
        span: (LayerId(0), LayerId(1)),
        ..Via::default()
    };
    blind.vias = std::sync::Arc::new(vec![via]);
    assert!(plan(&blind, "OSH Park 2-layer").is_err());
    assert!(plan(&blind, "JLC06161H-3313").is_ok());
}

/// KiCad reads the stack as we do, and finds nothing wrong with a board built as any of them.
#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_every_stackup() {
    let (folder, empty) = empty();
    for one in &STANDARDS {
        let new = built(&empty, &plan(&empty.board, one.name).unwrap());
        let path = folder.0.join(format!("{}.kicad_pcb", one.name));
        std::fs::write(&path, new.tree.to_bytes()).unwrap();
        // Saved again by KiCad, so that all it says is what it has understood.
        assert!(kicad(&["pcb", "upgrade", "--force", &shown(&path)]), "{}", one.name);
        let read = load(&path).board;
        assert_eq!(read.stackup, new.board.stackup, "{}", one.name);
        assert_eq!(
            (read.thickness, &read.layers),
            (new.board.thickness, &new.board.layers),
            "{}",
            one.name
        );
        let report = shown(&folder.0.join("drc.json"));
        assert!(kicad(&["pcb", "drc", "--format", "json", "-o", &report, &shown(&path)]));
        let report = std::fs::read_to_string(&report).unwrap();
        // An empty board has no outline, which is all there is to say.
        let types = report.matches("\"type\":").count();
        assert_eq!(
            (types, report.matches("\"invalid_outline\"").count()),
            (1, 1),
            "{report}"
        );
    }
}
