//! Reads a document from the command line, to try the crate on real ones:
//!
//! ```sh
//! cargo run --release -p ecad-documents --example look -- lm317.pdf about
//! cargo run --release -p ecad-documents --example look -- lm317.pdf text 4
//! cargo run --release -p ecad-documents --example look -- lm317.pdf find recommended layout
//! cargo run --release -p ecad-documents --example look -- lm317.pdf picture 12 page.png [left top right bottom]
//! ```
//!
//! In place of a file it takes a web address, and keeps what it fetches in the folder `$DOCUMENTS`.

use std::{env, fs, path::PathBuf, sync::atomic::AtomicBool, time::Instant};

use ecad_documents::{Document, Part, Shelf, Web};

fn main() -> Result<(), String> {
    let given: Vec<String> = env::args().skip(1).collect();
    let [from, what, rest @ ..] = given.as_slice() else {
        return Err("Give a file or an address, then about, text, find or picture.".to_owned());
    };
    let go_on = AtomicBool::new(false);
    let start = Instant::now();
    let path = if from.contains("://") {
        let folder = env::var_os("DOCUMENTS").map_or_else(|| env::temp_dir().join("ecad-documents"), PathBuf::from);
        let kept = Shelf::new(folder).get(from, Web::Allowed, &go_on)?;
        println!("{} from {}", kept.path.display(), kept.address);
        kept.path
    } else {
        from.into()
    };
    let document = Document::open(&path, &go_on)?;
    let opened = start.elapsed();
    let start = Instant::now();
    let number = |place: usize| rest.get(place).and_then(|word| word.parse().ok()).unwrap_or(1);
    match what.as_str() {
        "about" => {
            println!("{} ({} pages)", document.title(), document.page_count());
            for chapter in document.chapters() {
                println!("{:4}  {}{}", chapter.page, "  ".repeat(chapter.depth), chapter.title);
            }
        }
        "text" => println!("{}", document.text(number(0), &go_on)?),
        "find" => {
            for found in document.find(&rest.join(" "), 8, &go_on)? {
                println!("Page {}\n{}\n", found.page, found.lines.plain());
            }
        }
        "picture" => {
            let sides: Vec<f32> = rest.iter().skip(2).filter_map(|word| word.parse().ok()).collect();
            let part = match *sides.as_slice() {
                [left, top, right, bottom] => Some(Part {
                    left,
                    top,
                    right,
                    bottom,
                }),
                _ => None,
            };
            let picture = document.picture(number(0), part, &go_on)?;
            let to = rest.get(1).map_or("page.png", String::as_str);
            fs::write(to, &picture.png).map_err(|e| e.to_string())?;
            println!(
                "{to}: {} × {}, {} kB",
                picture.width,
                picture.height,
                picture.png.len() / 1000
            );
        }
        _ => return Err("Give about, text, find or picture.".to_owned()),
    }
    eprintln!("Opened in {:.0?}, done in {:.0?}", opened, start.elapsed());
    Ok(())
}
