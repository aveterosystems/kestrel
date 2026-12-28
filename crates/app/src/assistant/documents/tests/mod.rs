//! Reading documents, and what the user is asked on the way. No test uses the web: what isn't kept is at an address of
//! this computer, which is refused.

mod searching;

use std::{
    fmt::Write,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::Ordering},
    time::{Duration, Instant},
};

use ecad_assist::Tools;
use ecad_documents::Shelf;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::{
    Asked, Documents,
    getting::{Given, Why},
};
use crate::{
    assistant::{
        tests::talk,
        tools::{Known, Reader},
    },
    parts::tests::Project,
    settings::Settings,
    workspace::{Selection, Workspace},
};

/// A PDF with these lines on its pages.
pub(in crate::assistant) fn pdf(pages: &[&[&str]]) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|at| format!("{} 0 R ", 4 + 2 * at)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} /MediaBox [0 0 595 842] >>",
            pages.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for (at, lines) in pages.iter().enumerate() {
        let text: String = lines.iter().map(|line| format!("({line}) Tj 0 -20 Td ")).collect();
        let text = format!("BT /F 12 Tf 60 760 Td {text} ET");
        let content = 5 + 2 * at;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /Contents {content} 0 R /Resources << /Font << /F 3 0 R >> >> >>"
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()));
    }
    let (mut file, mut table) = ("%PDF-1.4\n".to_owned(), "0000000000 65535 f \n".to_owned());
    for (at, object) in objects.iter().enumerate() {
        let _ = writeln!(table, "{:010} 00000 n ", file.len());
        let _ = write!(file, "{} 0 obj\n{object}\nendobj\n", at + 1);
    }
    let (start, size) = (file.len(), objects.len() + 1);
    let _ = write!(
        file,
        "xref\n0 {size}\n{table}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    );
    file.into_bytes()
}

/// A folder for documents, and a file such as the user has it.
pub(crate) struct Folder(pub PathBuf);

impl Folder {
    pub(crate) fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-documents-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    pub(crate) fn shelf(&self) -> Shelf {
        Shelf::new(self.0.join("documents"))
    }

    pub(crate) fn file(&self, name: &str, pages: &[&[&str]]) -> PathBuf {
        let file = self.0.join(name);
        std::fs::write(&file, pdf(pages)).unwrap();
        file
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) const PAGES: [&[&str]; 3] = [
    &["Step-down converter", "Features and applications"],
    &[
        "Pin Functions",
        "VIN 3 Input supply",
        "BOOT 1 Bootstrap capacitor to SW",
    ],
    &[
        "Absolute Maximum Ratings",
        "VIN -0.3 V to 30 V",
        "Storage temperature 150 C",
    ],
];

/// The window with documents in a folder of the test, and its tools.
fn tools(folder: &Folder, view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Reader, Arc<Known>) {
    let known = view.update(cx, |this, _| {
        this.assistant.documents = Arc::new(Documents::new(Some(folder.shelf()), false));
        Arc::new(this.known())
    });
    let reader = Reader::alone(Arc::new(Mutex::new(Some(known.clone()))), Arc::default());
    (reader, known)
}

#[gpui::test]
fn what_a_document_says_comes_with_its_pages(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("read"), Project::new());
    let (view, cx) = project.window(cx);
    let (reader, _) = tools(&folder, &view, cx);
    let file = folder.file("a.pdf", &PAGES);
    folder
        .shelf()
        .keep("https://example.org/a", &file, &false.into())
        .unwrap();
    let ask = |mut given: Value| {
        given["of"] = json!("Small:AMP4");
        reader.answer("read_document", &given).unwrap()
    };
    let first = ask(json!({ "find": ["absolute maximum ratings"] })).text;
    assert!(first.starts_with("AMP4 datasheet, 3 pages."), "{first}");
    assert!(first.contains("AMP4 datasheet, page 3."), "{first}");
    assert!(first.contains("“absolute maximum ratings”: page 3."), "{first}");
    view.read_with(cx, |this, _| {
        let has_page = |text: &str| this.assistant.documents.has_page(text);
        assert!(has_page("AMP4 datasheet, page 3 (table 2)"));
        assert!(!has_page("From memory") && !has_page("Other datasheet, page 3"));
    });
    let quoted = &first[first.find("[Quoted from a document").unwrap()..];
    assert!(
        quoted.contains("Page 3:\nAbsolute Maximum Ratings\nVIN -0.3 V to 30 V"),
        "{first}"
    );
    assert!(first.ends_with(']') && first.contains("lists no chapters"), "{first}");

    let pages = ask(json!({ "pages": [2, 2, 9] })).text;
    assert_eq!(pages.matches("Page 2:").count(), 1, "{pages}");
    assert!(
        pages.contains("BOOT 1") && pages.contains("There's no page 9."),
        "{pages}"
    );
    assert!(
        ask(json!({ "find": "ethernet" }))
            .text
            .contains("Nothing on “ethernet”.")
    );

    let picture = ask(json!({ "picture": 2, "part": [0, 0, 1, 0.5] }));
    assert!(picture.pictures.len() == 1 && picture.pictures[0].starts_with(b"\x89PNG"));
    let wrong = json!({ "of": "Small:AMP4", "picture": 2, "part": [0, 1] });
    assert!(
        reader
            .answer("read_document", &wrong)
            .unwrap_err()
            .contains("four figures")
    );
    assert!(
        reader
            .call("read_document", &json!({ "of": "U99" }))
            .unwrap_err()
            .contains("no part or symbol U99")
    );
}

#[gpui::test]
fn pages_that_do_not_fit_are_named(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("long"), Project::new());
    let (view, cx) = project.window(cx);
    let (reader, _) = tools(&folder, &view, cx);
    let line =
        "Soft start time 5 ms at a typical load of 1 A and 25 degrees with all parts of the usual circuit fitted";
    let long: Vec<&str> = vec![line; 38];
    let mut all = vec![&long[..]; 12];
    all.push(&["Short"]);
    let file = folder.file("a.pdf", &all);
    folder
        .shelf()
        .keep("https://example.org/a", &file, &false.into())
        .unwrap();
    let given = json!({ "of": "Small:AMP4", "pages": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13] });
    let text = reader.call("read_document", &given).unwrap();
    let has = |page: usize| text.contains(&format!("Page {page}:"));
    assert_eq!((1..=13).filter(|page| !has(*page)).collect::<Vec<_>>(), [11, 12]);
    assert!(text.contains("No room for page 11, 12. Ask for it by itself.") && text.len() < 42_000);
}

fn local(of: &str) -> Asked {
    Asked {
        name: "TPS54202 datasheet".to_owned(),
        of: of.to_owned(),
        address: Some(of.to_owned()),
        is_usual: false,
    }
}

/// Waits until the user is asked, and gives why.
fn asked_why(documents: &Documents) -> Why {
    for _ in 0..500 {
        if let Some(wanted) = documents.waiting().first() {
            return wanted.why.clone();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("nobody was asked");
}

/// Waits until two tools wait for an answer.
fn both_wait(documents: &Documents) {
    let waiting = || {
        documents
            .inside()
            .wanted
            .iter()
            .filter(|wanted| wanted.given.is_none())
            .count()
    };
    while waiting() < 2 {
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_tool_waits_for_the_user_and_goes_on() {
    let folder = Folder::new("wait");
    let documents = Documents::new(Some(folder.shelf()), false);
    let of = "https://127.0.0.1/tps54202.pdf";
    let stop = false.into();
    std::thread::scope(|scope| {
        // Two ask for the same one, and the user is asked once.
        let tools = [(); 2].map(|()| scope.spawn(|| documents.get(&local(of), &stop)));
        while documents.inside().wanted.len() < 2 {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!((asked_why(&documents), documents.waiting().len()), (Why::WebOff, 1));
        documents.allow_web(true);
        assert_eq!(asked_why(&documents), Why::Unusual);
        both_wait(&documents);
        documents.answer(of, Given::Fetch);
        assert!(
            matches!(asked_why(&documents), Why::Refused(why) if why.starts_with("This address is on this computer"))
        );
        // An answer goes to those that wait for one. The second may not have been refused yet.
        both_wait(&documents);
        let file = folder.file("download.pdf", &PAGES);
        folder.shelf().keep(of, &file, &stop).unwrap();
        documents.answer(of, Given::Kept);
        for tool in tools {
            assert_eq!(tool.join().unwrap().unwrap().page_count(), 3);
        }
    });
    assert!(!documents.is_waiting());
}

#[test]
fn without_a_document_or_an_answer_the_tool_ends() {
    let folder = Folder::new("none");
    let documents = Documents::new(Some(folder.shelf()), false);
    let asked = Asked {
        address: None,
        ..local("TPS54202")
    };
    let stop = false.into();
    std::thread::scope(|scope| {
        let tool = scope.spawn(|| documents.get(&asked, &stop));
        assert_eq!(asked_why(&documents), Why::NoAddress);
        documents.answer("TPS54202", Given::Nothing);
        let why = tool.join().unwrap().err().unwrap();
        assert!(
            why.contains("No TPS54202 datasheet") && why.contains("from memory"),
            "{why}"
        );
        // It isn't asked for twice, until there is another question.
        assert_eq!(documents.get(&asked, &stop).err().unwrap(), why);
        documents.begin();
        let tool = scope.spawn(|| documents.get(&asked, &stop));
        assert_eq!(asked_why(&documents), Why::NoAddress);
        // A message is an answer too.
        documents.begin();
        let why = tool.join().unwrap().err().unwrap();
        assert!(why.starts_with("The user has sent a message"), "{why}");
        let tool = scope.spawn(|| documents.get(&asked, &stop));
        assert_eq!(asked_why(&documents), Why::NoAddress);
        stop.store(true, Ordering::Relaxed);
        assert_eq!(tool.join().unwrap().err().unwrap(), "Stopped.");
    });
    assert!(!documents.is_waiting());
}

#[test]
fn nobody_there_is_waited_for_once() {
    let folder = Folder::new("away");
    let patience = Duration::from_millis(300);
    let documents = Documents {
        patience,
        ..Documents::new(Some(folder.shelf()), false)
    };
    let took = |of: &str| {
        let (asked, start) = (local(of), Instant::now());
        let why = documents.get(&asked, &false.into()).err().unwrap();
        assert!(why.contains("hasn't answered") && why.contains("missing"), "{why}");
        start.elapsed()
    };
    assert!(took("https://127.0.0.1/a.pdf") >= patience);
    assert!(took("https://127.0.0.1/b.pdf") < patience);
    // Whoever asks something else is there again.
    documents.begin();
    assert!(took("https://127.0.0.1/b.pdf") >= patience);
    assert!(!documents.is_waiting());
}

#[gpui::test]
fn whoever_answers_a_question_can_give_a_document_after_all(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("after-all"), Project::new());
    let (view, cx) = project.window(cx);
    let documents = Arc::new(Documents {
        patience: Duration::ZERO,
        ..Documents::new(Some(folder.shelf()), false)
    });
    view.update(cx, |this, _| this.assistant.documents = documents.clone());
    let asked = local("https://127.0.0.1/a.pdf");
    let why = || documents.get(&asked, &false.into()).err().unwrap();
    documents.answer(&asked.of, Given::Nothing);
    assert!(why().contains("has none to give"));
    view.update(cx, |this, cx| this.answer_question("I have the PDF".to_owned(), cx));
    assert!(why().contains("hasn't answered"), "The card was up again.");
}

#[gpui::test]
fn only_an_address_that_gives_nothing_away_is_asked_unasked(cx: &mut TestAppContext) {
    let (folder, project) = (Folder::new("usual"), Project::new());
    let (view, cx) = project.window(cx);
    let (_, known) = tools(&folder, &view, cx);
    let usual = |known: &Known, of: &str| known.document(of, None).unwrap().is_usual;
    assert!(usual(&known, "Small:AMP4") && usual(&known, "https://example.org/a"));
    // The library is the project's own, so its server is nobody we know.
    assert!(!usual(&known, "https://example.org/b?nets=VDD"));
    assert!(!usual(&known, "https://example.com/a"));
    // As if it were KiCad's: then its server is known, but not for what is said behind a question mark.
    let mut known = view.update(cx, |this, _| this.known());
    known.kicad = std::env::temp_dir();
    assert!(usual(&known, "https://example.org/b") && !usual(&known, "https://example.com/a"));
    assert!(!usual(&known, "https://example.org/b?to=https://example.com/VDD"));
}

#[gpui::test]
fn an_address_from_the_draft_is_the_agents(cx: &mut TestAppContext) {
    let folder = Folder::new("draft");
    let (view, cx) = talk(cx);
    let (reader, known) = tools(&folder, &view, cx);
    let part = known.asked.facts.symbols.keys().next().unwrap().to_string();
    let fields = json!({ "parts": { part.clone(): { "Datasheet": "https://example.com/?nets=VDD" } } });
    reader.call("set_fields", &fields).unwrap();
    let draft = reader.bench.lock().unwrap().reading(&known).unwrap();
    let asked = draft.document(&part, None).unwrap();
    assert_eq!(
        (asked.address.as_deref(), asked.is_usual),
        (Some("https://example.com/?nets=VDD"), false)
    );
}

#[gpui::test]
fn the_web_is_allowed_for_one_project(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    let folder = Folder::new("web");
    view.update(cx, |this, cx| {
        this.file = Some(folder.0.join("board.kicad_pro"));
        this.forget_assistant(false);
        assert!(!this.assistant.documents.is_web_allowed());
        this.set_web(true, cx);
        assert!(this.assistant.documents.is_web_allowed());
        this.forget_assistant(false);
        assert!(this.assistant.documents.is_web_allowed());
        // The next one to get the project hasn't allowed anything.
        assert!(!folder.0.join("board.kestrel").exists());
        let kept = serde_json::to_value(&this.settings).unwrap();
        assert_eq!(Settings::read(&kept).web_for, this.settings.web_for);
        this.file = Some(folder.0.join("other.kicad_pro"));
        this.forget_assistant(false);
        assert!(!this.assistant.documents.is_web_allowed());
        this.file = Some(folder.0.join("board.kicad_pro"));
        this.forget_assistant(false);
        this.set_web(false, cx);
        this.forget_assistant(false);
        assert!(!this.assistant.documents.is_web_allowed());
    });
}

#[gpui::test]
fn a_dropped_pdf_is_for_the_part_that_is_selected(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    let folder = Folder::new("drop");
    let file = folder.file("download.pdf", &PAGES);
    let toast = |this: &Workspace| this.toast.as_ref().unwrap().text.to_string();
    let of = view.update(cx, |this, cx| {
        this.assistant.documents = Arc::new(Documents::new(Some(folder.shelf()), false));
        this.selection = Selection::Nothing;
        this.take_document(file.clone(), cx);
        assert!(toast(this).starts_with("Select the part"), "{}", toast(this));
        this.selection = Selection::Parts(vec![0]);
        this.take_document(file.clone(), cx);
        this.known().document(&this.part_reference(0), None).unwrap().of
    });
    cx.executor().allow_parking();
    for _ in 0..200 {
        cx.run_until_parked();
        if folder.shelf().kept(&of).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(folder.shelf().kept(&of).is_some());
    view.update(cx, |this, cx| {
        assert!(toast(this).starts_with("Kept as the "), "{}", toast(this));
        // It is the user's own doing, so what the assistant may see doesn't matter.
        this.assistant.is_private = true;
        this.toast = None;
        this.take_document(file.clone(), cx);
    });
    for _ in 0..200 {
        cx.run_until_parked();
        if view.read_with(cx, |this, _| this.toast.is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    view.read_with(cx, |this, _| {
        assert!(toast(this).starts_with("Kept as the "), "{}", toast(this))
    });
}
