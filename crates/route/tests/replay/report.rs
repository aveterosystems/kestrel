//! Adds up how it went.

use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Default)]
pub struct Report {
    tried: BTreeMap<String, (usize, usize)>,
    pub moves: Vec<Duration>,
    pub starts: Vec<Duration>,
    pub finishes: Vec<Duration>,
    pub worlds: Vec<Duration>,
}

impl Report {
    pub fn count(&mut self, what: &str, arrived: bool) {
        let entry = self.tried.entry(what.to_owned()).or_default();
        entry.0 += 1;
        entry.1 += usize::from(arrived);
    }

    pub fn add(&mut self, other: Self) {
        for (what, (tried, arrived)) in other.tried {
            let entry = self.tried.entry(what).or_default();
            *entry = (entry.0 + tried, entry.1 + arrived);
        }
        self.moves.extend(other.moves);
        self.starts.extend(other.starts);
        self.finishes.extend(other.finishes);
        self.worlds.extend(other.worlds);
    }

    pub fn print(&mut self, name: &str) {
        println!("{name}");
        for (what, (tried, arrived)) in &self.tried {
            println!("    {what}: {arrived} of {tried} arrived");
        }
        for (what, times) in [
            ("moves", &mut self.moves),
            ("starts", &mut self.starts),
            ("finishes", &mut self.finishes),
            ("worlds", &mut self.worlds),
        ] {
            times.sort();
            let Some(worst) = times.last() else { continue };
            let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
            println!(
                "    {what}: {} times, middle {:.2?}, 99 in 100 under {:.2?}, worst {worst:.2?}",
                times.len(),
                at(0.5),
                at(0.99)
            );
        }
    }
}
