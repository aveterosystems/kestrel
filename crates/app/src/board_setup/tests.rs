use gpui::{Modifiers, TestAppContext, px, size};

use super::{PAGES, SetupPage};
use crate::{example, workspace::tests::open};

#[gpui::test]
fn the_window_opens_on_what_was_asked_for_and_every_page_can_be_seen(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    for (command, page) in [
        ("classes", SetupPage::Classes),
        ("setup", SetupPage::Classes),
        ("stack", SetupPage::Stack),
    ] {
        view.update_in(cx, |this, window, cx| this.run(command, window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("setup").is_some(), "{command} opens it");
        view.update(cx, |this, _| assert_eq!(this.setup_page, page, "{command}"));
    }
    for (page, name) in PAGES {
        let at = cx.debug_bounds(name).expect("it is listed").center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        view.update(cx, |this, _| assert_eq!(this.setup_page, page));
    }
    cx.simulate_keystrokes("escape");
    view.update(cx, |this, _| {
        assert!(this.overlay.as_ref().is_none_or(|open| open.closing.is_some()));
    });
}
