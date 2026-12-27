//! The pages that say something about what is asked for, best first.
//!
//! - `words`: words as they are compared, and the names that makers have for the same thing

#[cfg(test)]
mod tests;
mod words;

use std::collections::HashMap;

use crate::{Chapter, Quoted, text::Line};
use words::{holds, names, words};

/// The lines shown before and after the one that fits best.
const AROUND: usize = 2;
/// Pages that fit this much worse than the best one are left out.
const LEAST: f64 = 0.3;
/// What another name for the same thing counts for.
const OTHER_NAME: f64 = 0.8;
/// What words count for that stand apart, against those next to each other.
const APART: f64 = 0.4;
/// What a page counts for that lists the changes of a document, as it names the chapters without saying what is in them.
const HISTORY: f64 = 0.5;

/// A page that says something about what was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Counted from 1.
    pub page: usize,
    /// The line that fits best, with the ones around it.
    pub lines: Quoted,
}

/// A line made ready to be compared.
struct Read {
    words: Vec<String>,
    is_heading: bool,
    /// On the list of chapters at the start, or repeated on many pages.
    is_aside: bool,
}

pub(crate) fn find(pages: &[&[Line]], chapters: &[Chapter], asked: &str, most: usize) -> Vec<Found> {
    let read = ready(pages);
    let names = names(asked);
    let rarity = rarity(&read, &names);
    let mut found: Vec<(f64, usize, usize)> = Vec::new();
    for (place, page) in read.iter().enumerate() {
        let scores: Vec<f64> = (0..page.len()).map(|line| score(page, line, &names, &rarity)).collect();
        let best = scores.iter().enumerate();
        let Some((line, best)) = best.max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0))) else {
            continue;
        };
        let others = scores.iter().sum::<f64>() - best;
        let whole: f64 = names.iter().take(1).flatten().filter_map(|word| rarity.get(word)).sum();
        let mut score = best + 0.1 * others.min(3.0 * best) + 0.8 * titled(chapters, place + 1, &names) * whole;
        if is_history(page) {
            score *= HISTORY;
        }
        found.push((score, place, line));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let enough = found.first().map_or(0.0, |best| best.0 * LEAST);
    found.retain(|(score, ..)| *score > 0.0 && *score >= enough);
    let shown = found.into_iter().take(most);
    shown
        .map(|(_, place, line)| Found {
            page: place + 1,
            lines: around(pages[place], line),
        })
        .collect()
}

/// How well the title of a chapter that starts on this page fits.
fn titled(chapters: &[Chapter], page: usize, names: &[Vec<String>]) -> f64 {
    let titles = chapters.iter().filter(|chapter| chapter.page == page);
    let titles: Vec<Vec<String>> = titles.map(|chapter| words(&chapter.title)).collect();
    let is_titled = |name: &Vec<String>| titles.iter().any(|title| holds(title, name));
    match names.iter().position(is_titled) {
        Some(0) => 1.0,
        Some(_) => OTHER_NAME,
        None => 0.0,
    }
}

fn is_history(page: &[Read]) -> bool {
    let name = words("revision history");
    page.iter()
        .any(|line| line.words.starts_with(&name) && line.words.len() < 4)
}

fn around(lines: &[Line], line: usize) -> Quoted {
    let is_full = |line: &&Line| !line.text.is_empty();
    let before = lines[..line].iter().rev().filter(is_full).take(AROUND);
    let mut shown: Vec<&str> = before.map(|line| line.text.as_str()).collect();
    shown.reverse();
    shown.extend(
        lines[line..]
            .iter()
            .filter(is_full)
            .take(AROUND + 1)
            .map(|line| line.text.as_str()),
    );
    Quoted::new(shown.join("\n"))
}

fn ready(pages: &[&[Line]]) -> Vec<Vec<Read>> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for text in pages
        .iter()
        .flat_map(|page| page.iter())
        .map(|line| without_numbers(&line.text))
    {
        *seen.entry(text).or_default() += 1;
    }
    // The lines at the top and bottom of every page name the document, and often the chapter.
    let is_repeated = |line: &Line| seen[&without_numbers(&line.text)] > 3.max(pages.len() / 5);
    let mut read = Vec::new();
    for page in pages {
        let usual = usual_size(page);
        let is_list = page.iter().filter(|line| is_entry(&line.text)).count() > 4;
        let lines = page.iter().map(|line| {
            let words = words(&line.text);
            let is_numbered = line.text.starts_with(|c: char| c.is_ascii_digit()) && line.text.contains('.');
            Read {
                is_heading: words.len() < 9 && (line.size > 1.1 * usual || is_numbered),
                is_aside: is_list || is_entry(&line.text) || is_repeated(line),
                words,
            }
        });
        read.push(lines.collect());
    }
    read
}

/// The size that most letters of a page have.
fn usual_size(page: &[Line]) -> f64 {
    let mut sizes: Vec<f64> = page
        .iter()
        .flat_map(|line| vec![line.size; line.text.len() / 8])
        .collect();
    sizes.sort_by(f64::total_cmp);
    sizes.get(sizes.len() / 2).copied().unwrap_or(0.0)
}

fn without_numbers(text: &str) -> String {
    text.chars().filter(|c| !c.is_ascii_digit()).collect()
}

/// A line of the list of chapters, with dots between the title and the page. Some tables of values have dots too.
fn is_entry(text: &str) -> bool {
    let has_dots = text.contains(".....") || text.contains(". . . .");
    let last = text.rsplit(['.', ' ']).next().unwrap_or_default();
    has_dots && !last.is_empty() && last.chars().all(|c| c.is_ascii_digit())
}

/// How much each word says: one that is on every page says little.
fn rarity(pages: &[Vec<Read>], names: &[Vec<String>]) -> HashMap<String, f64> {
    let on = |word: &String| {
        pages
            .iter()
            .filter(|page| page.iter().any(|line| line.words.contains(word)))
            .count()
    };
    let all = names.iter().flatten();
    let rarity = |word: &String| (1.0 + pages.len() as f64 / (1 + on(word)) as f64).ln();
    all.map(|word| (word.clone(), rarity(word))).collect()
}

/// How well a line fits. A name can go on in the line below.
fn score(page: &[Read], place: usize, names: &[Vec<String>], rarity: &HashMap<String, f64>) -> f64 {
    let line = &page[place];
    if line.is_aside || line.words.is_empty() {
        return 0.0;
    }
    let next = page[place + 1..]
        .iter()
        .find(|line| !line.words.is_empty())
        .filter(|line| !line.is_aside);
    let mut both = line.words.clone();
    both.extend(next.into_iter().flat_map(|next| next.words.iter().cloned()));
    let of_name = |(number, name): (usize, &Vec<String>)| {
        let (own, other) = if number == 0 { (1.0, APART) } else { (OTHER_NAME, 0.0) };
        let weight = |word: &String| rarity.get(word).copied().unwrap_or(0.0);
        if holds(&line.words, name) {
            let whole: f64 = name.iter().map(weight).sum();
            // A line that says hardly anything else is a heading too, whatever its size.
            let is_heading = line.is_heading || line.words.len() <= name.len() + 2;
            return own * whole * if is_heading { 1.6 } else { 1.0 };
        }
        // Words next to each other but for the end of the line.
        let is_broken = holds(&both, name) && !next.is_some_and(|next| holds(&next.words, name));
        if is_broken {
            return 0.9 * own * name.iter().map(weight).sum::<f64>();
        }
        other
            * name
                .iter()
                .filter(|word| line.words.contains(word))
                .map(weight)
                .sum::<f64>()
    };
    names.iter().enumerate().map(of_name).fold(0.0, f64::max)
}
