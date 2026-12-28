use gpui::{Entity, TestAppContext, VisualTestContext};

use super::*;
use crate::{design::Design, workspace::tests::open};

#[gpui::test]
fn it_is_said_after_another_message_and_not_where_it_is_in_sight(cx: &mut TestAppContext) {
    let (view, cx) = open(Design::nothing(), cx);
    let said = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(ms(600));
        cx.run_until_parked();
        view.read_with(cx, |this, _| this.toast.as_ref().map(|t| t.text.to_string()))
    };
    view.update(cx, |this, cx| {
        this.release = Release::Newer(Version::new(9, 0, 0));
        this.flash("Opening a board.", cx);
        this.tell_of_release(cx);
    });
    assert_eq!(said(&view, cx).as_deref(), Some("Opening a board."));
    view.update(cx, |this, _| this.toast = None);
    assert!(said(&view, cx).unwrap().contains("9.0.0 is out"));
    view.update_in(cx, |this, window, cx| {
        this.toast = None;
        this.show_release(window, cx);
        this.tell_of_release(cx);
        // Known already, so nothing was asked.
        assert_eq!(this.release, Release::Newer(Version::new(9, 0, 0)));
    });
    assert_eq!(said(&view, cx), None);
    for release in [Release::NotAsked, Release::Asking, Release::Newest, Release::Unknown] {
        view.update(cx, |this, cx| {
            this.release = release;
            this.tell_of_release(cx);
            cx.notify();
        });
        assert_eq!(said(&view, cx), None);
    }
}

#[gpui::test]
fn a_nightly_that_waits_is_said_and_stays_in_sight(cx: &mut TestAppContext) {
    let (view, cx) = open(Design::nothing(), cx);
    let version = Version::parse("0.1.0-nightly.20261228.57").unwrap();
    let foot = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| this.release_status().map(|(_, words)| words))
    };
    view.update(cx, |this, _| this.release = Release::Downloading(version.clone()));
    assert_eq!(foot(&view, cx), None);
    view.update(cx, |this, cx| {
        this.toast = None;
        this.release = Release::Ready(version.clone(), Waiting::at("/nowhere/program".into()));
        this.tell_of_release(cx);
        // It would be downloaded a second time.
        this.look_for_release(cx);
        assert!(matches!(this.release, Release::Ready(..)));
    });
    cx.executor().advance_clock(ms(600));
    cx.run_until_parked();
    let said = view.read_with(cx, |this, _| this.toast.as_ref().map(|toast| toast.text.to_string()));
    assert_eq!(said.as_deref(), Some("An update is ready. Restart to install it."));
    assert_eq!(foot(&view, cx), Some("Update ready"));
    view.update(cx, |this, _| this.release = Release::Failed(version, "No room.".into()));
    assert_eq!(foot(&view, cx), Some("Couldn't update"));
}

#[gpui::test]
fn going_back_stops_the_updates_and_going_on_does_not(cx: &mut TestAppContext) {
    let (view, cx) = open(Design::nothing(), cx);
    let nightly = |version: &str| Found {
        version: Version::parse(version).unwrap(),
        // Refused before anything is asked of GitHub.
        package: Some(Package {
            name: "x".into(),
            address: "https://x".into(),
            digest: None,
        }),
        change: String::new(),
    };
    view.update(cx, |this, cx| {
        this.settings.look_for_releases = true;
        this.go_to_nightly(nightly("999.0.0-nightly.20261228.57"), cx);
        assert!(this.settings.look_for_releases);
        assert!(matches!(this.release, Release::Downloading(_)));
        // One at a time.
        this.go_to_nightly(nightly("0.0.1-nightly.20261227.1"), cx);
        assert!(this.settings.look_for_releases);
        this.release = Release::Newest;
        this.go_to_nightly(nightly("0.0.1-nightly.20261227.1"), cx);
        assert!(!this.settings.look_for_releases);
        assert!(matches!(this.release, Release::Downloading(_)));
    });
}
