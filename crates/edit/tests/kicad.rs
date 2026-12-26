//! What KiCad's own program makes of a board that was edited and saved. Needs KiCad and the corpus:
//! `cargo test --release -- --ignored --test-threads=1`.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use common::dice::Dice;
use common::*;
use ecad_edit::*;
use ecad_kicad::{LoadedBoard, write_board};
use ecad_model::*;

/// Writes a board into a folder of its own, beside its project file.
fn put(loaded: &LoadedBoard, board: &Board, from: &Path) -> (Folder, PathBuf) {
    let (folder, path) = copy_of(from);
    let text = String::from_utf8_lossy(&write_board(loaded, board).unwrap().to_bytes()).into_owned();
    // The small board has a word that KiCad does not know, to see that it is kept.
    let known: Vec<&str> = text.lines().filter(|l| !l.contains("(future_word")).collect();
    std::fs::write(&path, known.join("\n")).unwrap();
    (folder, path)
}

fn free(b: &Board) -> Vec<Item> {
    let whole = |i: &Item| !matches!(i, Item::Property(..));
    all_items(b).into_iter().filter(whole).collect()
}

/// The board with nothing locked, and with a command done to all of it.
fn whole(loaded: &LoadedBoard, command: impl Fn(Vec<Item>) -> Command) -> (Board, Board) {
    let mut h = History::new(loaded.board.clone());
    let items = free(h.board());
    h.apply(&Command::Lock {
        items: items.clone(),
        locked: false,
    })
    .unwrap();
    let before = h.board().clone();
    let done = h.apply(&command(items)).unwrap();
    assert!(done.locked.is_empty());
    (before, h.board().clone())
}

/// Every place on each layer that KiCad's Gerber files draw to.
fn drawn(board: &Path) -> HashMap<String, Vec<Point>> {
    let folder = Folder::new("gerbers");
    let out = format!("{}/", folder.0.display());
    assert!(
        kicad(&["pcb", "export", "gerbers", "--no-x2", "-o", &out, &shown(board)]),
        "{}",
        board.display()
    );
    let mut layers = HashMap::new();
    for path in files(std::slice::from_ref(&folder.0), |n| !n.ends_with(".gbrjob")) {
        let text = std::fs::read_to_string(&path).unwrap();
        let place = |line: &str| {
            let rest = line.strip_prefix('X')?;
            let (x, rest) = rest.split_once('Y')?;
            let y = rest.split(['I', 'D']).next()?;
            Some(Point::new(x.parse().ok()?, -y.parse::<Nm>().ok()?))
        };
        let name = path.file_stem().unwrap().to_string_lossy();
        let layer = name.split_once('-').unwrap().1.replace('_', ".");
        layers.insert(layer, text.lines().filter_map(place).collect());
    }
    layers
}

/// The places in one list with none in the other a nanometre or two away. KiCad says where an outline starts
/// twice, and that may be another corner after a turn, so how often a place comes does not count.
fn strays(a: &[Point], b: &[Point]) -> Vec<Point> {
    let cell = |p: &Point| (p.x.div_euclid(1000), p.y.div_euclid(1000));
    let mut grid: HashMap<(Nm, Nm), Vec<Point>> = HashMap::new();
    b.iter().for_each(|p| grid.entry(cell(p)).or_default().push(*p));
    let is_near = |p: &Point| {
        let (x, y) = cell(p);
        let around = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j)));
        around
            .into_iter()
            .filter_map(|c| grid.get(&c))
            .flatten()
            .any(|q| p.distance(*q) <= 3.0)
    };
    a.iter().filter(|p| !is_near(p)).copied().collect()
}

/// Boards with parts on both sides, inner layers, zones, custom pads and odd angles.
fn chosen() -> Vec<PathBuf> {
    let names = [
        "padstacks_complex.kicad_pcb",
        "issue24758.kicad_pcb",
        "pic_programmer.kicad_pcb",
        "video.kicad_pcb",
        "ecc83-pp.kicad_pcb",
        "custom_pads.kicad_pcb",
        "StickHub.kicad_pcb",
        "complex_hierarchy.kicad_pcb",
    ];
    let mut found = boards();
    found.retain(|p| names.iter().any(|n| p.ends_with(n)));
    found
}

/// Does something to a whole board, and checks that KiCad draws what `place` says it should on every layer
/// but those with texts of parts, which stay readable and so do not simply move along.
fn check(command: impl Fn(Vec<Item>) -> Command, place: impl Fn(Point) -> Point, over: bool) {
    let mut count = 0;
    for path in chosen() {
        let loaded = load(&path);
        let (before, after) = whole(&loaded, &command);
        let (_one, before_path) = put(&loaded, &before, &path);
        let (_two, after_path) = put(&loaded, &after, &path);
        let (old, new) = (drawn(&before_path), drawn(&after_path));
        let texts = before
            .footprints
            .iter()
            .flat_map(|f| f.properties.iter().filter_map(|p| p.text.as_ref()).chain(&f.texts));
        let texts: LayerSet = texts.map(|t| t.layer).collect();
        // The files go by the user's names.
        let named = |l: &Layer| l.title.as_ref().unwrap_or(&l.name).replace('_', ".");
        for (id, layer) in (0..).map(LayerId).zip(&*before.layers) {
            // A circle starts at its right whichever way it was turned, and these are the layers that have them.
            let circles = matches!(
                layer.kind,
                LayerKind::Courtyard | LayerKind::Silk | LayerKind::Fab | LayerKind::User
            );
            let skipped = texts.contains(id) || circles;
            let Some(points) = old.get(&named(layer)).filter(|_| !skipped) else {
                continue;
            };
            let there = if over { before.opposite(id) } else { id };
            let moved: Vec<Point> = points.iter().map(|&p| place(p)).collect();
            let other = &new[&named(&before.layers[there.0 as usize])];
            let stray = [strays(&moved, other), strays(other, &moved)].concat();
            assert!(
                stray.is_empty(),
                "{} {} {:?}",
                path.display(),
                layer.name,
                stray.first()
            );
            count += moved.len();
        }
    }
    println!("{count} places drawn");
    assert!(count > 0);
}

#[test]
#[ignore]
fn a_moved_board_draws_the_same_elsewhere() {
    let by = Point::mm(3.0, -7.5);
    check(|items| Command::Move { items, by }, |p| p + by, false);
}

#[test]
#[ignore]
fn a_board_turned_a_quarter_draws_the_same_on_its_side() {
    let about = Point::mm(100.0, 80.0);
    let turn = |items| Command::Rotate {
        items,
        angle: 90.0,
        about: Pivot::Point(about),
    };
    check(turn, |p| (p - about).rotated(90.0) + about, false);
}

#[test]
#[ignore]
fn a_board_turned_over_draws_its_mirror_image_on_the_opposite_layers() {
    let about = Point::mm(100.0, 80.0);
    let over = |items| Command::TurnOver {
        items,
        about: Pivot::Point(about),
    };
    check(over, |p| Point::new(2 * about.x - p.x, p.y), true);
}

/// A part's name, x, y, angle and whether it is on the bottom.
type Placed = (String, f64, f64, f64, bool);

/// The parts KiCad places, with where, how far turned and on which side.
fn positions(board: &Path) -> Option<Vec<Placed>> {
    let out = board.with_extension("csv");
    if !kicad(&[
        "pcb",
        "export",
        "pos",
        "--format",
        "csv",
        "--units",
        "mm",
        "-o",
        &shown(&out),
        &shown(board),
    ]) {
        return None;
    }
    let text = std::fs::read_to_string(out).unwrap();
    let row = |line: &str| {
        let mut cells = line.rsplitn(5, ',');
        let side = cells.next()? == "bottom";
        let mut number = || cells.next()?.parse::<f64>().ok();
        let (angle, y, x) = (number()?, number()?, number()?);
        let name = cells.next()?.split("\",\"").next()?.trim_matches('"').to_owned();
        Some((name, x, y, angle, side))
    };
    Some(text.lines().skip(1).filter_map(row).collect())
}

#[test]
#[ignore]
fn kicad_opens_every_saved_board_and_finds_the_parts_where_they_were_put() {
    let (mut opened, mut placed, mut wrong) = (0, 0, Vec::new());
    for (seed, path) in (1..).zip(boards()) {
        let loaded = load(&path);
        let mut dice = Dice(seed);
        let mut h = History::new(loaded.board.clone());
        for _ in 0..15 {
            let _ = h.apply(&dice.command(h.board()));
        }
        // KiCad is strict about where each kind of item says that it is locked.
        let items = all_items(h.board());
        h.apply(&Command::Lock { items, locked: true }).unwrap();
        let (_folder, saved) = put(&loaded, h.board(), &path);
        let Some(rows) = positions(&saved) else {
            let (_folder, copy) = copy_of(&path);
            match positions(&copy) {
                None => println!("{} does not open as it is", path.display()),
                Some(_) => wrong.push(format!("{} no longer opens", path.display())),
            }
            continue;
        };
        opened += 1;
        for (name, x, y, angle, bottom) in rows {
            let is_there = |f: &&std::sync::Arc<Footprint>| {
                let far = (f.place.at.x as f64 / 1e6 - x).hypot(-f.place.at.y as f64 / 1e6 - y);
                let off = (f.place.angle - angle).rem_euclid(360.0);
                far < 0.001 && off.min(360.0 - off) < 0.001 && (f.side == Side::Bottom) == bottom
            };
            match h.board().footprints.iter().find(is_there) {
                Some(_) => placed += 1,
                None => wrong.push(format!("{}: {name} {x} {y} {angle} {bottom}", path.display())),
            }
        }
    }
    println!("{opened} boards opened, {placed} parts found");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How often KiCad's design rule check finds each kind of fault.
fn faults(board: &Path) -> BTreeMap<String, usize> {
    let out = board.with_extension("json");
    assert!(
        kicad(&["pcb", "drc", "--format", "json", "-o", &shown(&out), &shown(board)]),
        "{}",
        board.display()
    );
    let text = std::fs::read_to_string(out).unwrap();
    let mut faults = BTreeMap::new();
    for kind in text.split("\"type\": \"").skip(1) {
        *faults.entry(kind.split('"').next().unwrap().to_owned()).or_default() += 1;
    }
    faults
}

#[test]
#[ignore]
fn kicad_finds_the_same_faults_after_a_move_and_new_ones_after_a_collision() {
    for path in chosen()
        .iter()
        .filter(|p| p.ends_with("ecc83-pp.kicad_pcb") || p.ends_with("complex_hierarchy.kicad_pcb"))
    {
        let loaded = load(path);
        let by = Point::mm(10.0, 20.0);
        let (before, after) = whole(&loaded, |items| Command::Move { items, by });
        let ((_a, before_path), (_b, after_path)) = (put(&loaded, &before, path), put(&loaded, &after, path));
        let usual = faults(&before_path);
        assert_eq!(usual, faults(&after_path), "{}", path.display());

        // The first part goes on top of the second.
        let mut h = History::new(before.clone());
        let to = Setting::At(before.footprints[1].place.at);
        h.apply(&Command::Set {
            items: vec![Item::Footprint(0)],
            to,
        })
        .unwrap();
        let (_c, hit) = put(&loaded, h.board(), path);
        let worse = faults(&hit);
        println!("{}\n{usual:?}\n{worse:?}", path.display());
        let count = |f: &BTreeMap<String, usize>| {
            ["shorting_items", "courtyards_overlap", "clearance"]
                .iter()
                .filter_map(|k| f.get(*k))
                .sum::<usize>()
        };
        assert!(count(&worse) > count(&usual));
    }
}

/// Every group with its name and where the things in it are, whatever order they are in.
fn groups_of(b: &Board) -> Vec<(String, Vec<Point>)> {
    let groups = Groups::on(b);
    let places = |g: &Group| {
        let items = groups.items(g.src.unwrap());
        let mut places: Vec<Point> = items.iter().map(|&i| grip(b, i)).collect();
        places.sort_by_key(|p| (p.x, p.y));
        places
    };
    let mut all: Vec<_> = b.groups.iter().map(|g| (g.name.to_string(), places(g))).collect();
    all.sort_by_key(|g| (g.0.clone(), g.1.len(), g.1.first().map(|p| (p.x, p.y))));
    all
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_keeps_the_groups_of_a_saved_board() {
    let by = Point::mm(1.0, 2.0);
    let mut paths = chosen();
    paths.insert(0, small());
    for path in paths {
        let loaded = load(&path);
        if loaded.board.footprints.len() < 2 || loaded.board.tracks.len() < 2 {
            continue;
        }
        let mut h = History::new(loaded.board.clone());
        let some = |n: usize| (0..n as u32).map(Item::Footprint).collect::<Vec<_>>();
        let (few, more) = (some(1), some(2));
        let items = [few, vec![Item::Track(1)]].concat();
        let locked = false;
        h.apply(&Command::Lock {
            items: more.clone(),
            locked,
        })
        .unwrap();
        h.apply(&Command::Group { items: items.clone() }).unwrap();
        let all = Groups::on(h.board()).whole_around([items, more].concat(), None);
        h.apply(&Command::Group { items: all.clone() }).unwrap();
        h.apply(&Command::Move { items: all.clone(), by }).unwrap();
        h.apply(&Command::Duplicate { items: all, by }).unwrap();
        let (_folder, saved) = put(&loaded, h.board(), &path);
        assert!(
            kicad(&["pcb", "upgrade", "--force", &shown(&saved)]),
            "{}",
            path.display()
        );
        let (kept, wanted) = (groups_of(&load(&saved).board), groups_of(h.board()));
        assert!(wanted.len() >= 4);
        assert_eq!(kept, wanted, "{}", path.display());
    }
}
