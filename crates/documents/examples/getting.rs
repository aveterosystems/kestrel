//! Measures for how many parts the right datasheet is had and read:
//!
//! ```sh
//! cargo run --release -p ecad-documents --example getting -- parts.tsv folder
//! ```
//!
//! Each line of the list has the name of a part or its symbol, the address of its datasheet, and a word that the right document has on
//! its first pages, with tabs between them. What is in the folder isn't asked for again, and no server is asked twice
//! within ten seconds. A part whose maker gives passages in place of the document is marked and counted by itself.

use std::{
    collections::HashMap,
    env, fs,
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

use ecad_documents::{Document, Shelf, Web, gives_passages, host, passages};

const PAUSE: Duration = Duration::from_secs(10);
/// A document names its part on one of these.
const FIRST_PAGES: usize = 3;

fn main() -> Result<(), String> {
    let given: Vec<String> = env::args().skip(1).collect();
    let [list, folder] = given.as_slice() else {
        return Err("Give a list of parts and a folder for the documents.".to_owned());
    };
    let list = fs::read_to_string(list).map_err(|e| e.to_string())?;
    let shelf = Shelf::new(folder);
    let mut last: HashMap<String, Instant> = HashMap::new();
    let (mut right, mut in_passages, mut all) = (0, 0, 0);
    for line in list.lines().filter(|line| !line.trim().is_empty()) {
        let [name, address, word] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!("Not a name, an address and a word: {line}"));
        };
        let part = name.rsplit(':').next().unwrap_or(name);
        let server = host(address).unwrap_or_default();
        if shelf.kept(address).is_none()
            && let Some(before) = last.insert(server.clone(), Instant::now())
        {
            thread::sleep(PAUSE.saturating_sub(before.elapsed()));
            last.insert(server, Instant::now());
        }
        let start = Instant::now();
        let result = read(&shelf, part, address, word);
        all += 1;
        right += usize::from(result.is_ok());
        let (mark, said) = match result {
            Ok(said) => ("right", said),
            Err(why) if gives_passages(address) => match quoted(part) {
                Ok(said) => ("passages", said),
                Err(also) => ("NOT", format!("{why} {also}")),
            },
            Err(why) => ("NOT", why),
        };
        in_passages += usize::from(mark == "passages");
        println!("{mark}\t{name}\t{:.1} s\t{said}", start.elapsed().as_secs_f32());
    }
    println!("{right} of {all}, and passages of {in_passages} more");
    Ok(())
}

/// What the maker's own server says of the pins and limits of a part.
fn quoted(part: &str) -> Result<String, String> {
    let subjects = ["pin functions", "absolute maximum ratings"].map(str::to_owned);
    let found = passages(part, &subjects, Web::Allowed, &AtomicBool::new(false))?;
    let titles: Vec<String> = found.into_iter().map(|passage| passage.title).collect();
    match titles.is_empty() {
        true => Err("Its server has no passage on it either.".to_owned()),
        false => Ok(format!("{} passages: {}", titles.len(), titles.join(" | "))),
    }
}

fn read(shelf: &Shelf, part: &str, address: &str, word: &str) -> Result<String, String> {
    let go_on = AtomicBool::new(false);
    let kept = shelf.get(address, Web::Allowed, &go_on)?;
    let document = Document::open(&kept.path, &go_on)?;
    let pages = 1..=document.page_count().min(FIRST_PAGES);
    let texts: Vec<_> = pages.map(|page| document.text(page, &go_on)).collect();
    let said = format!(
        "{} pages, names it by its first letters: {:?}, “{}”, {}",
        document.page_count(),
        document.names(part, &go_on),
        document.title(),
        kept.address
    );
    if texts.iter().all(Result::is_err) {
        return Err(format!("Can't be read: {said}"));
    }
    let word = word.to_lowercase();
    let mut plain = texts.iter().flatten().map(|text| text.plain().to_lowercase());
    match plain.any(|text| text.contains(&word)) {
        true => Ok(said),
        false => Err(format!("Doesn't name {word}: {said}")),
    }
}
