//! Measures for how many parts the right datasheet is had and read:
//!
//! ```sh
//! cargo run --release -p ecad-documents --example getting -- parts.tsv folder
//! ```
//!
//! Each line of the list has the name of a part, the address of its datasheet, and a word that the right document has on
//! its first pages, with tabs between them. What is in the folder isn't asked for again, and no server is asked twice
//! within ten seconds.

use std::{
    collections::HashMap,
    env, fs,
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

use ecad_documents::{Document, Shelf, Web, host};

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
    let (mut right, mut all) = (0, 0);
    for line in list.lines().filter(|line| !line.trim().is_empty()) {
        let [name, address, word] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!("Not a name, an address and a word: {line}"));
        };
        let server = host(address).unwrap_or_default();
        if shelf.kept(address).is_none()
            && let Some(before) = last.insert(server.clone(), Instant::now())
        {
            thread::sleep(PAUSE.saturating_sub(before.elapsed()));
            last.insert(server, Instant::now());
        }
        let start = Instant::now();
        let result = read(&shelf, address, word);
        all += 1;
        right += usize::from(result.is_ok());
        let (mark, said) = match result {
            Ok(said) => ("right", said),
            Err(why) => ("NOT", why),
        };
        println!("{mark}\t{name}\t{:.1} s\t{said}", start.elapsed().as_secs_f32());
    }
    println!("{right} of {all}");
    Ok(())
}

fn read(shelf: &Shelf, address: &str, word: &str) -> Result<String, String> {
    let go_on = AtomicBool::new(false);
    let kept = shelf.get(address, Web::Allowed, &go_on)?;
    let document = Document::open(&kept.path, &go_on)?;
    let pages = 1..=document.page_count().min(FIRST_PAGES);
    let texts: Vec<_> = pages.map(|page| document.text(page, &go_on)).collect();
    let said = format!(
        "{} pages, “{}”, {}",
        document.page_count(),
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
