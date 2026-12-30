use ecad_model::Footprint;
use gpui::{Modifiers, TestAppContext, px, size};

use crate::{
    design::Design,
    part_names::{
        all_or_none,
        groups::{NamesBy, groups},
        shows,
    },
    workspace::tests::open,
};

fn part(design: &Design, reference: &str) -> usize {
    design.facts.part_of[reference]
}

#[test]
fn every_part_is_in_one_group_whatever_they_are_put_together_by() {
    let design = crate::example::design();
    for (by, name) in NamesBy::ALL {
        let mut all: Vec<_> = groups(&design, by).into_iter().flat_map(|group| group.parts).collect();
        let mut listed = design.facts.part_list.clone();
        all.sort_unstable();
        listed.sort_unstable();
        assert_eq!(all, listed, "{name}");
    }
}

#[test]
fn some_of_many_is_neither_all_nor_none() {
    assert_eq!(all_or_none([true, true].into_iter()), Some(true));
    assert_eq!(all_or_none([false].into_iter()), Some(false));
    assert_eq!(all_or_none([false, true].into_iter()), None);
    assert_eq!(all_or_none([].into_iter()), None);
}

#[test]
fn test_points_start_without_a_name_until_it_is_turned_on() {
    let design = crate::example::design();
    let named = |reference: &str| {
        let mut part = Footprint::clone(&design.board.footprints[design.facts.part_list[0]]);
        for property in part.properties.iter_mut().filter(|p| &*p.name == "Reference") {
            property.value = reference.into();
        }
        part
    };
    let point = named("TP1");
    assert!(shows(&Default::default(), &named("R1")));
    assert!(!shows(&Default::default(), &point) && !shows(&Default::default(), &named("H2")));
    assert!(shows(&[(point.uuid.to_string(), true)].into(), &point));
}

/// By a click on a chip and on the switch of its group, and it is there again when the project is.
#[gpui::test]
fn names_are_turned_off_and_stay_off(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(1400.)));
    let (one, name, group) = view.update(cx, |this, cx| {
        this.file = Some("/a/board.kicad_pcb".into());
        this.settings.recent = vec!["/a/board.kicad_pcb".into()];
        let group = this.part_names.groups[0].clone();
        this.part_names.open = Some(group.name.clone());
        cx.notify();
        let one = group.parts[0];
        (one, this.design.board.footprints[one].reference().to_owned(), group)
    });
    cx.run_until_parked();
    let mut click = |selector: String| {
        let at = cx
            .debug_bounds(selector.clone().leak())
            .unwrap_or_else(|| panic!("{selector}"));
        cx.simulate_click(at.center(), Modifiers::default());
        cx.run_until_parked();
    };
    click(format!("name of {name}"));
    let shown = |parts: &[usize], cx: &mut gpui::VisualTestContext| view.update(cx, |this, _| this.names_show(parts));
    // Some are on, so all of them come on first.
    click(format!("names switch {}", group.name));
    click(format!("name of {name}"));
    let cx = &mut *cx;
    assert_eq!(shown(&[one], cx), Some(false));
    assert_eq!(
        shown(&group.parts, cx),
        if group.parts.len() > 1 { None } else { Some(false) }
    );
    view.update(cx, |this, _| {
        let uuid = this.design.board.footprints[one].uuid.clone();
        assert!(this.part_names.unnamed().contains(&uuid));
        this.names_opened();
        this.fill_part_names();
        assert!(this.part_names.unnamed().contains(&uuid));
        this.file = Some("/another.kicad_pcb".into());
        this.names_opened();
        this.fill_part_names();
        assert!(!this.part_names.unnamed().contains(&uuid));
    });
}

#[gpui::test]
fn a_part_is_turned_off_from_its_menu_and_a_name_asked_for_shows(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        assert!(!this.is_available("partname"));
        let one = part(
            &this.design,
            this.design.board.footprints[this.design.facts.part_list[0]].reference(),
        );
        this.selection = crate::workspace::Selection::Parts(vec![one]);
        assert!(this.is_available("partname") && this.is_ticked("partname"));
        this.run("partname", window, cx);
        assert!(!this.is_ticked("partname"));
        this.board_shows.extras.remove("refs");
        this.run("partname", window, cx);
        assert!(this.is_ticked("partname") && this.board_shows.extras.contains("refs"));
    });
}
