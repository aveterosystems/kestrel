use std::{path::PathBuf, sync::Arc};

use super::{Library, library::Found};

#[test]
fn models_are_found_by_every_kind_of_path() {
    let root = std::env::temp_dir().join(format!("ecad-library-{}", std::process::id()));
    for (file, text) in [
        ("board/own.step", "bad"),
        ("board/old.wrl", "#VRML"),
        ("lib/R.3dshapes/R1.step", "bad"),
    ] {
        let file = root.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let library = Library {
        project: root.join("board"),
        names: [
            ("KICAD10_3DMODEL_DIR".to_owned(), root.join("lib")),
            ("MINE".to_owned(), root.join("lib/R.3dshapes")),
        ]
        .into(),
        inside: [(Arc::from("in.step"), Arc::from(&b"bad"[..]))].into(),
        made: Default::default(),
        cache: None,
    };
    let file = |path: &str| match library.find(path) {
        Ok(Found::File(p)) => Ok(p.strip_prefix(&root).unwrap().to_owned()),
        Ok(Found::Inside(_)) => Ok("inside".into()),
        Err(e) => Err(e),
    };
    let r1 = Ok(PathBuf::from("lib/R.3dshapes/R1.step"));
    assert_eq!(file("${KICAD10_3DMODEL_DIR}/R.3dshapes/R1.step"), r1);
    assert_eq!(file("${KICAD6_3DMODEL_DIR}/R.3dshapes/R1.wrl"), r1);
    assert_eq!(file("${KISYS3DMOD}\\R.3dshapes\\R1.wrl"), r1);
    assert_eq!(file("R.3dshapes/R1.wrl"), r1);
    assert_eq!(file(":MINE:R1.step"), r1);
    assert_eq!(file("${KIPRJMOD}/own.step"), Ok("board/own.step".into()));
    assert_eq!(file("own.step"), Ok("board/own.step".into()));
    assert_eq!(file("kicad-embed://in.step"), Ok("inside".into()));
    assert_eq!(
        file("kicad-embed://x.step"),
        Err("x.step isn't in the board file.".into())
    );
    assert_eq!(
        file("${NOWHERE_AT_ALL}/a.step"),
        Err("The path variable NOWHERE_AT_ALL isn't set.".into())
    );
    assert_eq!(file("${KIPRJMOD}/none.step"), Err("none.step wasn't found.".into()));
    assert_eq!(file("old.wrl"), Err("Only STEP models can be read.".into()));
    // A damaged file is a fault to report, wherever it is.
    assert!(library.read("own.step").is_err() && library.read("kicad-embed://in.step").is_err());
    std::fs::remove_dir_all(&root).unwrap();
}
