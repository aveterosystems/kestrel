//! What the agent does before the user is asked: searching the web, and trying another address.

use std::sync::atomic::AtomicBool;

use gpui::TestAppContext;
use serde_json::json;

use super::{Documents, Folder, Given, PAGES, local, tools};
use crate::{
    assistant::documents::{Asked, of_part, wants_datasheet},
    parts::tests::Project,
};

static GO_ON: AtomicBool = AtomicBool::new(false);
const ELSEWHERE: &str = "https://127.0.0.1/copy.pdf";

/// Documents of an agent that can search the web, with nobody there.
fn searching(folder: &Folder) -> Documents {
    let documents = Documents::alone(folder.0.join("documents"));
    documents.let_search(true);
    documents
}

fn from(address: &str) -> Asked {
    Asked {
        address: Some(address.to_owned()),
        is_usual: true,
        ..local("https://127.0.0.1/tps54202.pdf")
    }
}

#[test]
fn the_agent_searches_once_before_the_user_is_asked() {
    let folder = Folder::new("search");
    let documents = searching(&folder);
    let asked = Asked {
        address: None,
        ..local("TPS54202")
    };
    let why = |documents: &Documents| documents.get(&asked, &GO_ON).err().unwrap();
    let first = why(&documents);
    assert!(
        first.contains("names no web address") && first.contains("search the web"),
        "{first}"
    );
    let second = why(&documents);
    assert!(
        second.contains("hasn't answered") && second.contains("ask_user"),
        "{second}"
    );
    // Another question, another search.
    documents.begin();
    assert_eq!(why(&documents), first);
    // One that can't search has the user asked at once.
    documents.begin();
    documents.let_search(false);
    assert!(why(&documents).contains("hasn't answered"));
}

#[test]
fn a_document_from_elsewhere_is_kept_for_its_part() {
    let folder = Folder::new("elsewhere");
    let documents = searching(&folder);
    let asked = from(ELSEWHERE);
    // An address that gives nothing is the agent's to deal with.
    let why = documents.get(&asked, &GO_ON).err().unwrap();
    assert!(why.contains("without an address") && !documents.is_waiting(), "{why}");

    // As if it had been fetched. It is of another part, so it is read but not taken for that of this one.
    let other = folder.file("other.pdf", &PAGES);
    folder.shelf().keep(ELSEWHERE, &other, &GO_ON).unwrap();
    assert_eq!(documents.get(&asked, &GO_ON).unwrap().page_count(), 3);
    assert!(!documents.has(&asked.of));

    let right = folder.file("right.pdf", &[&["TPS54202 step-down converter"]]);
    folder.shelf().keep(ELSEWHERE, &right, &GO_ON).unwrap();
    documents.get(&asked, &GO_ON).unwrap();
    assert!(documents.has(&asked.of));

    // It can name the part and be of another one all the same, so a third address takes its place.
    let better = "https://127.0.0.1/better.pdf";
    let file = folder.file("better.pdf", &[&["TPS54202"], &["Ratings"]]);
    folder.shelf().keep(better, &file, &GO_ON).unwrap();
    assert_eq!(documents.get(&from(better), &GO_ON).unwrap().page_count(), 2);
    assert_eq!(documents.document(&asked.of).unwrap().page_count(), 2);
    // Not that of the user's own choice.
    folder.shelf().keep(&asked.of, &other, &GO_ON).unwrap();
    assert_eq!(documents.get(&from(better), &GO_ON).unwrap().page_count(), 3);
}

#[test]
fn a_document_that_comes_after_all_is_read() {
    let folder = Folder::new("after");
    let documents = searching(&folder);
    let asked = from("https://127.0.0.1/tps54202.pdf");
    documents.answer(&asked.of, Given::Nothing);
    assert!(documents.get(&asked, &GO_ON).err().unwrap().contains("none to give"));
    let file = folder.file("a.pdf", &PAGES);
    folder.shelf().keep(&asked.of, &file, &GO_ON).unwrap();
    assert!(documents.get(&asked, &GO_ON).is_ok());
}

#[gpui::test]
fn what_a_search_found_is_asked_unasked(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("found"), Project::new());
    let (view, cx) = project.window(cx);
    let (reader, known) = tools(&folder, &view, cx);
    let address = "https://example.com/amp4.pdf?v=2";
    let asked = || known.document("Small:AMP4", Some(address)).unwrap();
    assert!(!asked().is_usual && asked().is_elsewhere());
    known.documents.found([address.to_owned()]);
    assert!(asked().is_usual);
    // It stays the datasheet of the part.
    assert_eq!((&*asked().of, asked().part()), ("https://example.org/a", Some("AMP4")));
    assert!(known.document("Small:AMP4", Some("VDD")).is_err());

    // The agent is told when a document is of something else.
    let file = folder.file("a.pdf", &PAGES);
    folder.shelf().keep(address, &file, &GO_ON).unwrap();
    let given = json!({ "of": "Small:AMP4", "address": address });
    let said = ecad_assist::Tools::call(&reader, "read_document", &given).unwrap();
    assert!(said.contains("don't name AMP4"), "{said}");
}

#[test]
fn chips_want_a_datasheet_and_resistors_do_not() {
    let named = from(ELSEWHERE);
    let unnamed = Asked {
        address: None,
        ..named.clone()
    };
    assert!(wants_datasheet("U1", &unnamed) && wants_datasheet("D3", &named));
    assert!(!wants_datasheet("D3", &unnamed) && !wants_datasheet("R1", &named) && !wants_datasheet("#PWR01", &unnamed));
    assert!(of_part(&crate::design::Design::nothing(), None, "U1").is_none());
}
