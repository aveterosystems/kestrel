//! A PDF that is open: its title, its chapters, and the way to its text and pictures.
//!
//! - `bounds`: what it may take when it is unpacked
//! - `chapters`: the chapters it lists
//! - `leaders`: its rows of dots
//! - `margins`: what stands at the top and the bottom of all pages

mod bounds;
mod chapters;
mod leaders;
mod margins;
#[cfg(test)]
mod tests;

use std::{
    fs::File,
    io::Read,
    num::NonZero,
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use hayro::{
    hayro_interpret::InterpreterCache,
    hayro_syntax::{DecryptionError, LoadPdfError, Pdf},
};

use crate::{
    Found, Part, Picture, Quoted, find,
    picture::{LONGEST, draw},
    text::{self, Gone, Line},
    watch::{STACK, Unfinished, watched},
};

pub use chapters::Chapter;
use leaders::without_leaders;
use margins::Margins;

/// The largest file that is opened. The longest manuals of microcontrollers have about half of this.
pub(crate) const MOST_BYTES: u64 = 100 << 20;

/// How many letters of a part's name its datasheet has to say, and on how many of its first pages that is looked for.
/// Tried on the datasheets of 34 common parts: 32 name their part so, but those of the L7805 and the SHT30 say L78 and
/// SHT3x. So it is a reason to look, and none to refuse a document.
const NAMED_BY: usize = 6;
const FIRST_PAGES: usize = 3;

const TO_OPEN: Duration = Duration::from_secs(20);
const TO_READ: Duration = Duration::from_secs(60);
const TO_DRAW: Duration = Duration::from_secs(20);

/// An open document. It can be shared between threads, and a copy costs nothing.
///
/// Pages are counted from 1, as a viewer counts them, which isn't always the number printed on them.
#[derive(Clone)]
pub struct Document {
    inside: Arc<Inside>,
}

struct Inside {
    pdf: Pdf,
    title: String,
    chapters: Vec<Chapter>,
    /// Why no page of it can be drawn.
    undrawable: Option<String>,
    /// The lines of all pages, or why there are none, once they have been asked for.
    lines: OnceLock<Vec<Result<Vec<Line>, String>>>,
    margins: OnceLock<Margins>,
}

impl Document {
    /// Opens a PDF. The error says what it is instead, or what is wrong with it.
    pub fn open(path: &Path, stop: &AtomicBool) -> Result<Self, String> {
        let unreadable = |e| format!("Couldn't read the file: {e}");
        let file = File::open(path).map_err(unreadable)?;
        let mut bytes = Vec::new();
        file.take(MOST_BYTES + 1).read_to_end(&mut bytes).map_err(unreadable)?;
        Self::from_bytes(bytes, stop)
    }

    /// Opens the PDF that is in memory.
    pub fn from_bytes(bytes: Vec<u8>, stop: &AtomicBool) -> Result<Self, String> {
        if bytes.len() as u64 > MOST_BYTES {
            return Err(format!(
                "This file is larger than {} MB and wasn't read.",
                MOST_BYTES >> 20
            ));
        }
        if let Some(other) = not_a_pdf(&bytes) {
            return Err(other.to_owned());
        }
        let inside = watched(TO_OPEN, stop, |_| Inside::open(bytes));
        let inside = Arc::new(inside.map_err(|why| in_words(why, "Opening this PDF"))??);
        Ok(Self { inside })
    }

    /// What the document calls itself. Nothing if it doesn't say, and often only the name of a file.
    pub fn title(&self) -> &str {
        &self.inside.title
    }

    pub fn page_count(&self) -> usize {
        self.inside.pdf.pages().len()
    }

    /// The chapters it lists, in order. Many short datasheets list none.
    pub fn chapters(&self) -> &[Chapter] {
        &self.inside.chapters
    }

    /// Whether one of the first pages names a part, as its own datasheet does. The first six letters and digits count, as
    /// a document is often about a family. `None` if that can't be told: the name says too little, or the pages have no
    /// text.
    pub fn names(&self, part: &str, stop: &AtomicBool) -> Option<bool> {
        let bare = |text: &str| -> String {
            let letters = text.chars().filter(char::is_ascii_alphanumeric);
            letters.map(|c| c.to_ascii_lowercase()).collect()
        };
        let part: String = bare(part).chars().take(NAMED_BY).collect();
        if part.len() < 4 || !part.contains(|c: char| c.is_ascii_digit()) || !part.contains(char::is_alphabetic) {
            return None;
        }
        let pages = (1..=self.page_count().min(FIRST_PAGES)).filter_map(|page| self.lines(page, stop).ok());
        // With the lines at the top, as the name of the part is often one of them.
        let joined = |lines: Vec<Line>| lines.iter().map(|line| bare(&line.text)).collect();
        let mut texts: Vec<String> = pages.map(joined).collect();
        if texts.iter().all(String::is_empty) {
            return None;
        }
        texts.push(bare(self.title()));
        Some(texts.iter().any(|text| text.contains(&part)))
    }

    /// The text of a page, without what stands at the top and the bottom of all pages once those have been read. The
    /// error says why there is none, such as that the page is a scanned picture.
    pub fn text(&self, page: usize, stop: &AtomicBool) -> Result<Quoted, String> {
        let lines = self.lines(page, stop)?;
        let margins = match self.inside.lines.get() {
            Some(all) if page > 1 => self.inside.margins.get_or_init(|| Margins::of(all)),
            _ => &Margins::default(),
        };
        let lines = margins.without(page - 1, &lines);
        let words: Vec<String> = lines.iter().map(|line| without_leaders(&line.text)).collect();
        Ok(Quoted::new(words.join("\n")))
    }

    /// All lines of a page.
    fn lines(&self, page: usize, stop: &AtomicBool) -> Result<Vec<Line>, String> {
        self.check(page)?;
        if let Some(all) = self.inside.lines.get() {
            return all[page - 1].clone();
        }
        let inside = self.inside.clone();
        let read = move |stop: &AtomicBool| inside.lines_of(page - 1, &InterpreterCache::new(), stop);
        watched(TO_READ, stop, read).map_err(|why| in_words(why, "Reading this page"))?
    }

    /// The pages that say something about what is asked for, best first and at most `most`.
    pub fn find(&self, words: &str, most: usize, stop: &AtomicBool) -> Result<Vec<Found>, String> {
        let inside = self.inside.clone();
        if inside.lines.get().is_none() {
            let read = watched(TO_READ, stop, move |stop| inside.read_all(stop));
            read.map_err(|why| in_words(why, "Reading this document"))?;
        }
        let pages = self.inside.lines.get().map(Vec::as_slice).unwrap_or_default();
        if let Some(Err(why)) = pages.iter().find(|page| page.is_err())
            && pages.iter().all(Result::is_err)
        {
            return Err(why.clone());
        }
        let readable: Vec<&[Line]> = pages.iter().map(|page| page.as_deref().unwrap_or_default()).collect();
        Ok(find::find(&readable, &self.inside.chapters, words, most))
    }

    /// A picture of a page, or of a part of it, which is then larger.
    pub fn picture(&self, page: usize, part: Option<Part>, stop: &AtomicBool) -> Result<Picture, String> {
        self.picture_within(LONGEST, page, part, stop)
    }

    /// The same with no more dots than this along the longer side. Half as many cost a model a quarter.
    pub fn picture_within(
        &self,
        longest: u16,
        page: usize,
        part: Option<Part>,
        stop: &AtomicBool,
    ) -> Result<Picture, String> {
        self.check(page)?;
        if let Some(why) = &self.inside.undrawable {
            return Err(why.clone());
        }
        let inside = self.inside.clone();
        let drawn = watched(TO_DRAW, stop, move |stop| {
            // Reading it first says whether it is safe to draw, which can't be stopped once it has begun.
            let page = &inside.pdf.pages()[page - 1];
            text::read(page, &InterpreterCache::new(), stop).map_err(|why| gone_in_words(why).to_owned())?;
            draw(page, part, longest)
        });
        drawn.map_err(|why| in_words(why, "Drawing this page"))?
    }

    fn check(&self, page: usize) -> Result<(), String> {
        match self.page_count() {
            count if (1..=count).contains(&page) => Ok(()),
            1 => Err("There's no such page. The document has one page.".to_owned()),
            count => Err(format!(
                "There's no page {page}. The document has {count} pages, from 1."
            )),
        }
    }
}

impl Inside {
    fn open(bytes: Vec<u8>) -> Result<Self, String> {
        bounds::check_file(&bytes)?;
        let pdf = Pdf::new(bytes).map_err(|why| match why {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => {
                "This PDF asks for a password. Save a copy of it without one."
            }
            LoadPdfError::Decryption(_) => "This PDF is encrypted in a way that can't be read here.",
            LoadPdfError::Invalid => "This PDF is damaged and can't be read. Download it again.",
        })?;
        if pdf.pages().is_empty() {
            return Err("This PDF is damaged: no page of it can be found. Download it again.".to_owned());
        }
        let undrawable = bounds::check_streams(&pdf)?;
        let title = pdf.metadata().title.as_deref().map(chapters::words).unwrap_or_default();
        Ok(Self {
            title,
            chapters: chapters::chapters(&pdf),
            undrawable,
            lines: OnceLock::new(),
            margins: OnceLock::new(),
            pdf,
        })
    }

    fn lines_of<'a>(
        &'a self,
        place: usize,
        cache: &InterpreterCache<'a>,
        stop: &AtomicBool,
    ) -> Result<Vec<Line>, String> {
        let page = text::read(&self.pdf.pages()[place], cache, stop).map_err(|why| gone_in_words(why).to_owned())?;
        let number = place + 1;
        if page.nameless * 3 > page.count {
            return Err(format!(
                "The letters of page {number} can't be read, as its fonts don't say what they are. Look at the picture \
                 of the page."
            ));
        }
        let lines = text::lines(&page);
        match (lines.is_empty(), page.images) {
            (false, _) => Ok(lines),
            (true, 0) => Err(format!("Page {number} has no text.")),
            (true, _) => Err(format!(
                "Page {number} is a scanned picture without text. Look at the picture of the page."
            )),
        }
    }

    /// Reads all pages, several at a time.
    fn read_all(&self, stop: &AtomicBool) {
        let count = self.pdf.pages().len();
        let next = AtomicUsize::new(0);
        let threads = thread::available_parallelism()
            .map_or(1, NonZero::get)
            .div_ceil(2)
            .min(count);
        let read = || {
            let cache = InterpreterCache::new();
            let places = std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|n| *n < count));
            places.map(|n| (n, self.lines_of(n, &cache, stop))).collect::<Vec<_>>()
        };
        let mut lines = vec![Err("This page couldn't be read.".to_owned()); count];
        thread::scope(|scope| {
            let start = |_| thread::Builder::new().stack_size(STACK).spawn_scoped(scope, read).ok();
            let running: Vec<_> = (0..threads).filter_map(start).collect();
            for (place, read) in running.into_iter().filter_map(|thread| thread.join().ok()).flatten() {
                lines[place] = read;
            }
        });
        // Half a document would be taken for all of it from then on.
        if !stop.load(Ordering::Relaxed) {
            let _ = self.lines.set(lines);
        }
    }
}

/// What a file is that is no PDF.
pub(crate) fn not_a_pdf(bytes: &[u8]) -> Option<&'static str> {
    // Some have a few bytes in front of the mark.
    let start = &bytes[..bytes.len().min(1024)];
    if start.windows(5).any(|bytes| bytes == b"%PDF-") {
        return None;
    }
    let text = String::from_utf8_lossy(start).to_lowercase();
    let is_page = ["<!doctype html", "<html", "<head", "<script"]
        .iter()
        .any(|mark| text.contains(mark));
    Some(match start {
        [] => "The file is empty.",
        _ if is_page => "This is a web page and not a PDF.",
        [b'P', b'K', 3, 4, ..] => "This is a ZIP or an Office file and not a PDF. Save it as a PDF first.",
        _ => "This isn't a PDF.",
    })
}

fn in_words(why: Unfinished, what: &str) -> String {
    match why {
        Unfinished::Stopped => "Stopped.".to_owned(),
        Unfinished::TooLong => format!("{what} took too long, so it was given up."),
        Unfinished::Failed => format!("{what} failed. The file may be damaged."),
    }
}

fn gone_in_words(why: Gone) -> &'static str {
    match why {
        Gone::TooMuch => "This page asks for far more work than a page of a datasheet does, so it was given up.",
        Gone::Stopped => "Stopped.",
        Gone::Failed => "This page is damaged and can't be read.",
    }
}
