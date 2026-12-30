use super::*;

#[gpui::test]
fn choosing_a_finding_goes_there_and_lights_it(cx: &mut TestAppContext) {
    let (view, cx) = shown("choosing", true, cx);
    view.update_in(cx, |this, window, cx| {
        this.select(Selection::Vias(vec![]), false, cx);
        // The board has a layout of its own, without the list.
        this.arrange_views_apart(true, cx);
        this.set_view(View::Schematic, cx);
        this.show_table(TableTab::Drc, window, cx);
        let all = found(this, Set::Board);
        let at = all
            .all
            .iter()
            .position(|f| f.kind == CLOSE && !f.is_accepted())
            .unwrap();
        this.choose_finding(Set::Board, at, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!((this.view, &this.selection), (View::Board, &Selection::Nothing));
        assert_eq!(this.settings.layout.dock, Some(TableTab::Drc));
        let mut lit = this.selected_items().to_vec();
        lit.sort_by_key(|item| format!("{item:?}"));
        assert_eq!(lit, [ecad_render::Item::Track(0), ecad_render::Item::Track(1)]);
        // From edge to edge: the tracks are 0.2 mm wide and 0.3 mm apart.
        let gap = this.chosen_finding().unwrap().0.gap.expect("it has been measured");
        assert_eq!([gap.from.y, gap.to.y].map(|y| y.min(y)), [mm(0.1), mm(0.2)]);
        assert_eq!(gap.from.x, gap.to.x);
        assert_eq!(this.chosen_marks(DrawingId::Board).len(), 1);
        let words = this
            .chosen_finding()
            .unwrap()
            .1
            .figures_in_words(crate::settings::Unit::Mm);
        assert_eq!(words.unwrap(), ["0.100 mm now", "0.200 mm required"]);
        assert!(this.chosen_marks(DrawingId::Sheet).is_empty());
        assert_eq!(this.place_in_kind(), Some((1, 1)));
        // Selecting something leaves it.
        this.select(Selection::Tracks(vec![2]), false, cx);
        assert!(this.chosen_finding().is_none());
    });
}

#[gpui::test]
fn a_finding_on_a_sheet_opens_the_schematic(cx: &mut TestAppContext) {
    let (view, cx) = shown("sheet", true, cx);
    view.update(cx, |this, cx| {
        this.set_view(View::Board, cx);
        this.choose_finding(Set::Schematic, 0, cx);
        assert_eq!(this.view, View::Schematic);
        assert_eq!(this.chosen_symbols().len(), 1);
        assert_eq!(this.chosen_marks(DrawingId::Sheet).len(), 1);
        // A part with no footprint can only be shown on its sheet.
        let all = found(this, Set::Board);
        let missing = Kind::Board(drc::Kind::MissingFootprint);
        let at = all.all.iter().position(|f| f.kind == missing).unwrap();
        assert!(matches!(all.all[at].place, Place::Sheet { sheet: 0, .. }));
        this.choose_finding(Set::Board, at, cx);
        assert_eq!(this.chosen_marks(DrawingId::Sheet).len(), 1);
    });
}

#[gpui::test]
fn next_and_previous_go_round(cx: &mut TestAppContext) {
    let (view, cx) = shown("stepping", true, cx);
    cx.simulate_keystrokes("f8");
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let count = found(this, Set::Board).open();
        let at = |this: &Workspace| this.chosen_finding().map(|(chosen, _)| (chosen.set, chosen.at));
        let first = at(this);
        assert!(first.is_some_and(|(set, _)| set == Set::Board));
        let mut seen = vec![first];
        for _ in 1..count {
            this.run("nextfound", window, cx);
            assert!(!seen.contains(&at(this)), "each comes once");
            seen.push(at(this));
        }
        this.run("nextfound", window, cx);
        assert_eq!(at(this), first);
        this.run("prevfound", window, cx);
        assert_eq!(at(this), seen[count - 1]);
    });
}

#[gpui::test]
fn marks_can_be_hidden(cx: &mut TestAppContext) {
    let (view, cx) = shown("marks", true, cx);
    view.update(cx, |this, cx| {
        let all = found(this, Set::Board);
        let on_board = |f: &&crate::checks::finding::Finding| matches!(f.place, Place::Board { .. });
        let errors = all
            .all
            .iter()
            .filter(on_board)
            .filter(|f| f.severity == Severity::Error);
        let flags = this.flags_on(DrawingId::Board);
        let striped = flags.shown_by_things.iter().filter(|(_, is_error)| *is_error);
        assert_eq!(flags.errors.len() + striped.count(), errors.count());
        assert!(!this.faults().is_empty());
        // Two loose pins and a part without a footprint.
        let sheet = this.flags_on(DrawingId::Sheet);
        let errors = sheet.shown_by_things.iter().filter(|(_, is_error)| *is_error);
        assert_eq!((errors.count(), sheet.shown_by_things.len()), (2, 3));
        assert_eq!(this.faults_on_sheet().len(), 3);
        this.show_extra("marks", cx);
        assert!(this.faults().is_empty() && this.faults_on_sheet().is_empty());
        assert!(this.flags_on(DrawingId::Board).is_empty() && this.flags_on(DrawingId::Sheet).is_empty());
    });
}
