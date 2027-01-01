use super::*;
use crate::made::{GO_ON, Made, deflated, texts};

fn why(made: &Made) -> String {
    made.open().err().expect("it was opened")
}

fn hello() -> String {
    texts(&[(50.0, 700.0, 12.0, "Input voltage 20 V")])
}

#[test]
fn title_pages_and_chapters_are_read() {
    let mut made = Made::new(&[&hello(), &hello(), &hello()]);
    made.trailer("/Info 50 0 R");
    made.set(
        1,
        "<< /Pages 2 0 R /Outlines 10 0 R /Names << /Dests << /Names [(five) [9 0 R /Fit]] >> >> >>",
    );
    assert_eq!(made.add("<< /First 11 0 R >>"), 10);
    made.add("<< /Title (Pins) /Dest [5 0 R /Fit] /Next 12 0 R /First 13 0 R >>");
    // This one leads back to the one before, which would never end.
    made.add("<< /Title <FEFF004C00610079006F00750074> /A << /S /GoTo /D (five) >> /Next 11 0 R >>");
    made.add("<< /Title (Supply) /Dest [1 /Fit] >>");
    while made.add("null") < 49 {}
    made.add("<< /Title (A \\215test\\216 part) >>");
    let document = made.open().unwrap();
    assert_eq!((document.title(), document.page_count()), ("A “test” part", 3));
    let chapters: Vec<_> = document
        .chapters()
        .iter()
        .map(|c| (c.title.as_str(), c.page, c.depth))
        .collect();
    assert_eq!(chapters, [("Pins", 1, 0), ("Supply", 2, 1), ("Layout", 3, 0)]);
    assert!(document.text(0, &GO_ON).is_err() && document.text(4, &GO_ON).is_err());
    assert_eq!(
        document.text(4, &GO_ON).unwrap_err(),
        "There's no page 4. The document has 3 pages, from 1."
    );
}

#[test]
fn a_datasheet_names_its_part_or_the_family() {
    let page = texts(&[(50.0, 700.0, 12.0, "TLV755P 500-mA regulator. ICM-42688-P")]);
    let document = Made::new(&[&page]).open().unwrap();
    let names = |part: &str| document.names(part, &GO_ON);
    assert_eq!((names("TLV75533PDBV"), names("ICM-42688-P")), (Some(true), Some(true)));
    assert_eq!((names("TLV70033"), names("AP2112K-3.3")), (Some(false), Some(false)));
    assert_eq!((names("10k"), names("Crystal"), names("100")), (None, None, None));
}

#[test]
fn what_is_no_pdf_is_named() {
    let what = |bytes: &[u8]| Document::from_bytes(bytes.to_vec(), &GO_ON).err().unwrap();
    assert_eq!(what(b"\n<!DOCTYPE HTML><html>"), "This is a web page and not a PDF.");
    assert_eq!(what(b""), "The file is empty.");
    assert_eq!(
        what(b"PK\x03\x04...."),
        "This is a ZIP or an Office file and not a PDF. Save it as a PDF first."
    );
    assert_eq!(what(&[0x89, b'P', b'N', b'G']), "This isn't a PDF.");
    assert!(what(b"%PDF-1.7\nnothing else").contains("damaged"));
}

#[test]
fn a_file_with_a_password_is_named() {
    let mut made = Made::new(&[&hello()]);
    let key = "00".repeat(32);
    let encrypt = format!("/Encrypt << /Filter /Standard /V 1 /R 2 /P -4 /O <{key}> /U <{key}> >> /ID [<00> <00>]");
    made.trailer(&encrypt);
    assert_eq!(
        why(&made),
        "This PDF asks for a password. Save a copy of it without one."
    );
}

#[test]
fn a_page_without_words_says_so() {
    let mut made = Made::new(&["/X Do", "", "q 200 0 0 200 50 50 cm /P Do Q"]);
    let picture = made.add_stream(
        "/Type /XObject /Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray",
        &[0, 255],
    );
    made.set(
        2,
        &format!(
            "<< /Type /Pages /Kids [5 0 R 7 0 R 9 0 R] /Count 3 /MediaBox [0 0 595 842] \
         /Resources << /XObject << /P {picture} 0 R >> >> >>"
        ),
    );
    let document = made.open().unwrap();
    assert_eq!(document.text(2, &GO_ON).unwrap_err(), "Page 2 has no text.");
    let scanned = document.text(3, &GO_ON).unwrap_err();
    assert!(scanned.contains("scanned picture"), "{scanned}");
    assert!(document.find("voltage", 3, &GO_ON).unwrap_err().contains("Page 1"));
}

#[test]
fn a_picture_shows_the_page_or_a_part_of_it() {
    // A black square in the upper left quarter.
    let document = Made::new(&["0 421 200 421 re f"]).open().unwrap();
    let whole = document.picture(1, None, &GO_ON).unwrap();
    assert_eq!((whole.width, whole.height), (1413, 2000));
    let small = document.picture_within(1000, 1, None, &GO_ON).unwrap();
    assert_eq!((small.width, small.height), (707, 1000));
    let part = |left, top, right, bottom| {
        let picture = document.picture(
            1,
            Some(Part {
                left,
                top,
                right,
                bottom,
            }),
            &GO_ON,
        )?;
        let mut reader = png::Decoder::new(std::io::Cursor::new(picture.png))
            .read_info()
            .unwrap();
        let mut dots = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut dots).unwrap();
        assert_eq!((info.width, info.height), (picture.width, picture.height));
        // What a model would shrink is wasted.
        assert!(info.width.div_ceil(28) * info.height.div_ceil(28) <= 4784 && info.width.max(info.height) <= 2000);
        assert!(info.width.max(info.height) > 1800);
        Ok::<_, String>(dots)
    };
    assert!(part(0.0, 0.0, 0.3, 0.4).unwrap().iter().all(|dot| *dot == 0));
    assert!(part(0.4, 0.0, 1.0, 1.0).unwrap().iter().all(|dot| *dot == 255));
    for (left, right) in [(0.5, 0.4), (-0.1, 0.5), (0.5, 1.1), (0.5, 0.5), (f32::NAN, 0.5)] {
        assert!(part(left, 0.0, right, 1.0).is_err());
    }
}

#[test]
fn a_small_file_that_unpacks_to_gigabytes_is_refused() {
    let zeros = deflated(&vec![b' '; 210 << 20]);
    assert!(zeros.len() < 1 << 20);
    let mut plain = Made::new(&[&hello()]);
    plain.add_stream("/Filter /FlateDecode", &zeros);
    let mut twice = Made::new(&[&hello()]);
    twice.add_stream("/Filter [/FlateDecode /FlateDecode]", &deflated(&zeros));
    // One that is read before anything else is known.
    let mut list = Made::new(&[&hello()]);
    list.add_stream("/Type /ObjStm /N 1 /First 10 /Fil#74er /FlateDecode", &zeros);
    for made in [plain, twice, list] {
        assert!(why(&made).contains("far more than a datasheet"));
    }
}

/// As in the datasheet of a current sensor, with several such fonts between two streams.
#[test]
fn a_font_whose_name_holds_that_of_a_filter_is_none() {
    let mut made = Made::new(&[&hello()]);
    for _ in 0..3 {
        made.add("<< /Type /Font /BaseFont /TJLZWW+Times /Widths [1 2] /W [3] >>");
    }
    made.add_stream("/Filter /FlateDecode", &deflated(b"font"));
    assert_eq!(made.open().unwrap().page_count(), 1);
}

#[test]
fn one_large_page_used_many_times_is_refused() {
    let mut made = Made::new(&[&hello()]);
    let content = made.add_stream("/Filter /FlateDecode", &deflated(&vec![b' '; 100 << 20]));
    let page = format!("<< /Type /Page /Parent 2 0 R /Contents {content} 0 R >>");
    let kids: String = (0..7).map(|_| format!("{} 0 R ", made.add(&page))).collect();
    made.set(
        2,
        &format!("<< /Type /Pages /Count 7 /MediaBox [0 0 595 842] /Kids [{kids}] >>"),
    );
    assert!(why(&made).contains("far more than a datasheet"));
}

#[test]
fn a_picture_too_large_for_memory_is_not_drawn() {
    // The second says it is small, and its own head says otherwise.
    let head = [0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0xFF, 0xFF, 0xFF, 0xFF, 3];
    let sizes = [
        ("/Width 60000 /Height 60000", &[0; 9][..]),
        ("/Width 8 /Height 8 /Filter /DCTDecode", &head),
    ];
    for (size, data) in sizes {
        let mut made = Made::new(&[&hello()]);
        made.add_stream(
            &format!("/Type /XObject /Subtype /Image /BitsPerComponent 8 {size}"),
            data,
        );
        let document = made.open().unwrap();
        assert!(
            document
                .picture(1, None, &GO_ON)
                .unwrap_err()
                .contains("too large to draw")
        );
        assert_eq!(document.text(1, &GO_ON).unwrap().plain(), "Input voltage 20 V");
    }
}

#[test]
fn a_page_that_never_ends_is_given_up() {
    // Each form draws the next one ten times, which makes a million million of them.
    let mut made = Made::new(&["/X Do"]);
    let forms: Vec<usize> = (0..12).map(|n| 10 + n).collect();
    while made.add("null") < 9 {}
    for form in &forms {
        let entries = format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 595 842] /Resources << /XObject << /X {} 0 R >> >>",
            form + 1
        );
        made.add_stream(&entries, "/X Do ".repeat(10).as_bytes());
    }
    made.add_stream("/Type /XObject /Subtype /Form /BBox [0 0 595 842]", b"0 0 10 10 re f");
    made.set(
        2,
        "<< /Type /Pages /Kids [5 0 R] /Count 1 /MediaBox [0 0 595 842] \
                 /Resources << /XObject << /X 10 0 R >> >> >>",
    );
    let document = made.open().unwrap();
    let start = std::time::Instant::now();
    for why in [
        document.text(1, &GO_ON).unwrap_err(),
        document.picture(1, None, &GO_ON).unwrap_err(),
    ] {
        assert!(why.contains("far more work"), "{why}");
    }
    assert!(start.elapsed() < Duration::from_secs(15));
    assert_eq!(document.text(1, &AtomicBool::new(true)).unwrap_err(), "Stopped.");
}

/// Whatever is done to a file, the answer is a document or words.
#[test]
fn cut_and_altered_files_get_an_answer() {
    let table = texts(&[
        (50.0, 700.0, 9.0, "VIN"),
        (200.0, 700.0, 9.0, "20 V"),
        (50.0, 680.0, 9.0, "GND"),
    ]);
    let mut made = Made::new(&[&table, &hello()]);
    made.set(1, "<< /Type /Catalog /Pages 2 0 R /Outlines 8 0 R >>");
    made.add("<< /First 9 0 R >>");
    made.add("<< /Title (Pins) /Dest [5 0 R /Fit] >>");
    made.add_stream(
        "/Filter /FlateDecode /Type /ObjStm /N 1 /First 5",
        &deflated(b"11 0 << /A 1 >>"),
    );
    try_altered(&made.bytes(), 400);
}

/// The same with real datasheets, from the folder `$DATASHEETS`.
#[test]
#[ignore = "needs a folder of datasheets"]
fn cut_and_altered_datasheets_get_an_answer() {
    let folder = std::env::var_os("DATASHEETS").expect("say where they are in DATASHEETS");
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        println!("{}", path.display());
        try_altered(&std::fs::read(&path).unwrap(), 60);
    }
}

fn try_altered(whole: &[u8], times: u64) {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = |below: usize| {
        // xorshift, which gives the same files each time.
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for time in 0..times {
        let mut bytes = whole.to_vec();
        match time % 3 {
            0 => bytes.truncate(random(whole.len())),
            1 => (0..1 + random(30)).for_each(|_| bytes[random(whole.len())] = random(256) as u8),
            _ => {
                let (from, to) = (random(whole.len()), random(whole.len()));
                let length = random(400).min(whole.len() - from.max(to));
                bytes.copy_within(from..from + length, to);
            }
        }
        let Ok(document) = Document::from_bytes(bytes, &GO_ON) else {
            continue;
        };
        let page = 1 + random(document.page_count());
        for answer in [
            document.text(page, &GO_ON).map(|_| ()),
            document.find("input voltage", 3, &GO_ON).map(|_| ()),
            document.picture(page, None, &GO_ON).map(|_| ()),
        ] {
            assert!(answer.as_ref().err().is_none_or(|why| why.ends_with('.')), "{answer:?}");
        }
    }
}

#[test]
fn a_list_of_chapters_is_given_without_its_dots_and_never_found() {
    let entries = ["Features", "Pin functions", "Ratings", "Timing", "Layout"];
    let entries: Vec<String> = entries
        .iter()
        .map(|title| format!("{title} . . . . . . . . 2"))
        .collect();
    let place = |line: usize| 700.0 - 15.0 * line as f64;
    let lines = entries.iter().enumerate();
    let lines: Vec<_> = lines.map(|(n, entry)| (50.0, place(n), 10.0, entry.as_str())).collect();
    let pins = texts(&[
        (50.0, 700.0, 10.0, "Pinout, etc. in V1.5"),
        (50.0, 600.0, 10.0, "Pin 1 is the input"),
    ]);
    let document = Made::new(&[&texts(&lines), &pins]).open().unwrap();
    let found = document.find("pin functions", 2, &GO_ON).unwrap();
    assert_eq!(found.iter().map(|found| found.page).collect::<Vec<_>>(), [2]);
    let text = |page| document.text(page, &GO_ON).unwrap().plain().to_owned();
    assert!(
        text(1).starts_with("Features ... 2\nPin functions ... 2"),
        "{}",
        text(1)
    );
    assert!(text(2).starts_with("Pinout, etc. in V1.5"));
}
