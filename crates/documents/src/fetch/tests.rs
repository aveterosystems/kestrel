use std::{fs, io::Cursor};

use super::*;
use crate::made::GO_ON;

const PDF: &str = "%PDF-1.7 and so on";

fn answer(status: u16, location: Option<&str>, body: &str) -> Result<Answer, String> {
    Ok(Answer {
        status,
        location: location.map(str::to_owned),
        body: Box::new(Cursor::new(body.to_owned())),
    })
}

fn get(start: &str, ask: &dyn Fn(&str) -> Result<Answer, String>) -> Result<Came, String> {
    answer::get(address::read(start).unwrap(), &|url| ask(url.as_str()))
}

#[test]
fn we_go_where_we_are_sent() {
    let came = get("http://ti.com/lit/ds/tps.pdf", &|url| match url {
        // Without encryption it is never asked.
        "https://ti.com/lit/ds/tps.pdf" => answer(302, Some("http://www.ti.com/x"), ""),
        "https://www.ti.com/x" => answer(301, Some("../y.pdf?a=b"), ""),
        "https://www.ti.com/y.pdf?a=b" => answer(200, None, PDF),
        other => panic!("{other}"),
    });
    let came = came.unwrap();
    assert_eq!(
        (came.bytes.as_slice(), came.from.as_str()),
        (PDF.as_bytes(), "https://www.ti.com/y.pdf?a=b")
    );
    let round = get("https://ti.com/", &|_| answer(302, Some("/"), ""));
    assert!(round.unwrap_err().contains("more than 8 times"));
}

#[test]
fn what_came_instead_is_said() {
    let page =
        r##"<html><a href="/downloads/CH224.PDF">one</a><a href='#top'><a href="http://x.com/b.pdf?c=1&amp;d=2">"##;
    let why = get("https://wch.com/a", &|_| answer(200, None, page)).unwrap_err();
    assert_eq!(
        why,
        "The link gives a web page and not a PDF. Drop the PDF in. PDFs it links to: \
         https://wch.com/downloads/CH224.PDF https://x.com/b.pdf?c=1&d=2"
    );
    let refused = get("https://we-online.com/a.pdf", &|_| answer(403, None, "<html>")).unwrap_err();
    assert!(
        refused.starts_with("we-online.com refuses to give this to a program (403)."),
        "{refused}"
    );
    assert!(refused.ends_with("Open the link in a browser, then drop the PDF in."));
    assert!(
        get("https://nxp.com/a", &|_| answer(404, None, ""))
            .unwrap_err()
            .contains("nothing at this address")
    );
    assert!(
        get("https://nxp.com/a", &|_| answer(200, None, ""))
            .unwrap_err()
            .contains("The file is empty.")
    );
}

#[test]
fn a_document_is_asked_for_once() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::new(folder.path().join("documents"));
    let address = "http://ti.com/a.pdf";
    let off = shelf.get(address, Web::Off, &GO_ON).unwrap_err();
    assert_eq!(off, "The web is off for this project. Allow it, or drop the PDF in.");
    assert!(!folder.path().join("documents").exists());

    let (asked, from) = ("https://ti.com/a.pdf", "https://www.ti.com/b.pdf");
    let kept = shelf::keep(&shelf.folder, asked, from, PDF.as_bytes()).unwrap();
    assert_eq!(
        (kept.address.as_str(), fs::read(&kept.path).unwrap()),
        ("https://www.ti.com/b.pdf", PDF.into())
    );
    assert!(kept.fetched > 1_700_000_000);
    // The web isn't needed for it any more.
    assert_eq!(shelf.get(address, Web::Off, &GO_ON).unwrap(), kept);
    // A copy that was changed is no longer what came.
    fs::write(&kept.path, "%PDF-1.7 something else").unwrap();
    assert!(shelf.get(address, Web::Off, &GO_ON).is_err());
}

#[test]
fn a_document_from_the_user_is_kept_for_what_it_is_given_for() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::new(folder.path().join("documents"));
    let file = folder.path().join("download.pdf");
    fs::write(&file, "<html>Sign in").unwrap();
    let why = shelf.keep("TPS54202", &file, &GO_ON).unwrap_err();
    assert_eq!(why, "This is a web page and not a PDF.");
    assert_eq!(shelf.kept("TPS54202"), None);

    fs::write(&file, crate::made::Made::new(&[""]).bytes()).unwrap();
    for of in ["TPS54202", "http://ti.com/a.pdf"] {
        let kept = shelf.keep(of, &file, &GO_ON).unwrap();
        assert_eq!(shelf.kept(of), Some(kept));
    }
    // The same address, as it is fetched.
    assert!(shelf.get("https://ti.com/a.pdf", Web::Off, &GO_ON).is_ok());
    assert_eq!(shelf.kept("TPS54202D"), None);
}

#[test]
fn only_a_web_address_has_a_host() {
    assert_eq!(host("http://www.ti.com/a.pdf").as_deref(), Some("www.ti.com"));
    for other in ["TPS54202", "~", "", "file:///etc/passwd", "Device:R"] {
        assert_eq!(host(other), None, "{other}");
    }
}

#[test]
fn nothing_on_this_computer_is_asked() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::new(folder.path());
    for address in [
        "https://127.0.0.1/a.pdf",
        "http://localhost:8080/a.pdf",
        "https://[::1]/a.pdf",
    ] {
        let why = shelf.get(address, Web::Allowed, &GO_ON).unwrap_err();
        assert!(
            why.starts_with("This address is on this computer or its network."),
            "{address}: {why}"
        );
    }
}

/// Asks two makers, once each.
#[test]
#[ignore = "needs the web"]
fn real_makers_are_understood() {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::new(folder.path());
    let get = |address| shelf.get(address, Web::Allowed, &GO_ON);
    let kept = get("http://www.ti.com/lit/ds/symlink/tps62170.pdf").unwrap();
    let document = crate::Document::open(&kept.path, &GO_ON).unwrap();
    assert!(document.title().contains("TPS6217x"), "{}", document.title());
    assert!(get("https://www.we-online.com/components/products/datasheet/693072010801.pdf").is_err());
}
