use ecad_kicad::parse_footprint;
use ecad_make::body::{Form, Length, Part, Whole, Word, description};
use ecad_model::{Board, Point, Schematic, mm};
use ecad_parts::plain_layers;
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::*;
use crate::{
    design::Design,
    footprint_editor::FootprintEditor,
    parts::tests::Project,
    settings::Unit,
    workspace::{Workspace, tests::open},
};

/// The editor with a new footprint of two pads through the board, in a project of its own.
fn window<'a>(folder: &Project, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let mut design = Design::new(Board::default(), Schematic::default());
    design.library.project = folder.path().to_owned();
    let (view, cx) = open(design, cx);
    view.update_in(cx, |this, window, cx| {
        this.run("newfp", window, cx);
        this.footprint.open.as_mut().unwrap().pad_kind = ecad_model::PadKind::Through;
        this.run("fp-pad", window, cx);
        this.footprint_tool_clicked(Point::mm(-2.5, 0.), false, cx);
        this.footprint_tool_clicked(Point::mm(2.5, 0.), false, cx);
    });
    (view, cx)
}

fn editor(this: &Workspace) -> &FootprintEditor {
    this.footprint.open.as_deref().unwrap()
}

#[gpui::test]
fn a_body_is_made_typed_refused_and_undone(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    view.update_in(cx, |this, window, cx| {
        this.start_body(Body::default(), cx);
        assert!(this.is_body_shown() && editor(this).body().is_some());
        this.edit_body(|body| Some(body.add_solid(Form::Box, None)), cx);
        assert_eq!(editor(this).body_part(), Some(Part::Solid(0)));

        this.run("duplicate", window, cx);
        assert_eq!(editor(this).body().unwrap().solids.len(), 2);
        this.run("delete", window, cx);
        assert_eq!(editor(this).body().unwrap().solids.len(), 1);
        this.select_body_part(Part::Solid(0), cx);

        let height = BodyField::Length(Length::Size(2));
        let mut set = |field, typed: &str| this.set_on_body(field, typed, Unit::Mm, cx);
        set(height, "8").unwrap();
        assert!(set(height, "tall").is_err());
        assert!(set(BodyField::Word(Word::Copies(0)), "0").is_err());
        assert!(set(BodyField::Word(Word::Source), "from memory").is_err());
        set(BodyField::Word(Word::Source), "Part datasheet, page 3").unwrap();
        let of = |this: &Workspace| editor(this).body().unwrap().length(Part::Solid(0), Length::Size(2));
        assert_eq!(of(this), Some(mm(8.)));
        this.step_footprint(true, cx);
        this.step_footprint(true, cx);
        assert_eq!(of(this), Some(mm(2.)));
        (0..3).for_each(|_| this.step_footprint(true, cx));
        assert!(editor(this).body().unwrap().solids.is_empty());
        this.step_footprint(true, cx);
        assert!(editor(this).body().is_none() && editor(this).model().is_none());
        for _ in 0..4 {
            this.step_footprint(false, cx);
        }
        assert_eq!(editor(this).body().unwrap().sources.len(), 1);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        let wrong = editor(this).wrong_with_body().unwrap();
        assert!(
            wrong.iter().any(|why| why.starts_with("There's no overall size.")),
            "{wrong:?}"
        );
    });
}

#[gpui::test]
fn a_body_is_saved_beside_the_footprint_and_read_back(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let file = folder.path().join("Mine.pretty/Two.kicad_mod");
    let models = folder.path().join("Mine.3dshapes");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&models).unwrap();
    // Someone else's model of that name stays.
    std::fs::write(models.join("Two.step"), "ISO-10303-21;").unwrap();
    view.update_in(cx, |this, window, cx| {
        this.start_body(Body::default(), cx);
        this.edit_body(|body| Some(body.add_solid(Form::Cylinder, None)), cx);
        this.edit_body(|body| Some(body.add_pins()), cx);
        this.set_on_body(BodyField::Whole(Whole::Total(2)), "2", Unit::Mm, cx)
            .unwrap();
        this.save_footprint_to(file.clone(), None, window, cx);
    });
    cx.run_until_parked();
    let read = |file: &std::path::Path| std::fs::read(file).unwrap();
    assert_eq!(read(&models.join("Two.step")), b"ISO-10303-21;");
    let lines = description(&read(&models.join("Two_2.step"))).unwrap();
    let saved = parse_footprint(read(&file), &file, &plain_layers()).unwrap().footprint;
    assert_eq!(&*saved.models[0].path, "${KIPRJMOD}/Mine.3dshapes/Two_2.step");

    view.update_in(cx, |this, window, cx| {
        assert!(!editor(this).has_changes());
        this.open_footprint_file(file.clone(), window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!(editor(this).body().unwrap().to_string(), lines);
        // It is written over its own file from then on.
        this.edit_body(|body| body.copy(Part::Solid(0)), cx);
    });
    view.update_in(cx, |this, window, cx| this.save_footprint(window, cx));
    cx.run_until_parked();
    assert_ne!(description(&read(&models.join("Two_2.step"))).unwrap(), lines);
    assert!(!models.join("Two_3.step").exists());
}

#[gpui::test]
fn a_file_is_used_moved_and_taken_away(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    view.update_in(cx, |this, window, cx| {
        this.use_model_file(folder.path().join("part.pdf"), window, cx);
        assert!(editor(this).model().is_none());
        this.use_model_file(folder.path().join("models/part.STEP"), window, cx);
        assert_eq!(&*editor(this).model().unwrap().path, "${KIPRJMOD}/models/part.STEP");
        let mut set = |field, typed: &str| this.set_on_body(field, typed, Unit::Mm, cx);
        set(BodyField::Offset(2), "1.5").unwrap();
        set(BodyField::Turn(0), "-90").unwrap();
        assert!(set(BodyField::Scale(1), "0").is_err());
        let model = editor(this).model().unwrap().clone();
        assert_eq!((model.offset, model.rotate), ([0., 0., 1.5], [270., 0., 0.]));
        this.use_model_file("/elsewhere/part.wrl".into(), window, cx);
        assert_eq!(&*editor(this).model().unwrap().path, "/elsewhere/part.wrl");
        this.put_model(None, cx).unwrap();
        assert!(editor(this).model().is_none());
        this.step_footprint(true, cx);
        assert!(editor(this).model().is_some());
    });
}

#[gpui::test]
fn a_body_that_cant_be_built_leaves_the_last_one_on_show(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let shown = |this: &Workspace| editor(this).body.made.as_ref().unwrap().scene.clone();
    view.update(cx, |this, cx| this.start_body(Body::default(), cx));
    cx.run_until_parked();
    let empty = view.read_with(cx, |this, _| shown(this));
    assert!(
        empty.board.footprints[0].models.is_empty(),
        "no other shape stands in for it"
    );
    view.update(cx, |this, cx| {
        this.edit_body(|body| Some(body.add_solid(Form::Box, None)), cx)
    });
    cx.run_until_parked();
    let whole = view.read_with(cx, |this, _| shown(this));
    assert_eq!(whole.board.footprints[0].models.len(), 1);
    view.update(cx, |this, cx| {
        let chamfer = BodyField::Length(Length::Chamfer);
        this.set_on_body(chamfer, "9", Unit::Mm, cx).unwrap();
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(Arc::ptr_eq(&shown(this), &whole));
        let wrong = editor(this).wrong_with_body().unwrap();
        assert!(wrong[0].contains("too much for its size"), "{wrong:?}");
    });
}
