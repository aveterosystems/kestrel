//! The thread that writes the log, and deleting from it.

use std::{collections::HashMap, fs, path::Path, sync::mpsc::Receiver, time::Duration};

use rusqlite::{Connection, ErrorCode, Params, Result, Transaction, TransactionBehavior, params};

/// It writes what a tool is to be given.
const WRITING: &str = "writing";
/// How long another window that writes is waited for.
const PATIENCE: Duration = Duration::from_secs(5);

/// Something that an agent did.
pub(super) struct Entry {
    pub agent: String,
    /// In seconds since 1970.
    pub at: f64,
    pub what: Told,
}

pub(super) enum Told {
    /// Something of this kind that takes no time.
    Point(&'static str, Point),
    /// More words of this kind. They go with those before them.
    More(&'static str, String),
    /// The words after this don't go with those before it.
    Break,
    /// It begins to write what this tool is to be given.
    Writing(String),
    /// So many letters more of that.
    Grew(usize),
    Called {
        call: u64,
        name: String,
        given: String,
    },
    Answered {
        call: u64,
        answer: Answered,
    },
}

/// What a tool gave.
pub(super) struct Answered {
    pub text: String,
    pub pictures: usize,
    pub failed: bool,
}

#[derive(Default)]
pub(super) struct Point {
    pub name: Option<String>,
    pub given: Option<String>,
    pub text: Option<String>,
    pub failed: bool,
}

impl Point {
    fn named(name: String) -> Self {
        Self {
            name: Some(name),
            ..Self::default()
        }
    }

    fn saying(words: String) -> Self {
        Self {
            text: Some(words),
            ..Self::default()
        }
    }
}

/// The log of one conversation while it is written.
pub(super) struct Writer {
    file: Connection,
    conversation: String,
    /// What each agent is in the middle of saying: its kind and its row.
    open: HashMap<String, (&'static str, i64)>,
    /// The rows of the calls that are under way.
    calls: HashMap<u64, i64>,
}

impl Writer {
    pub fn open(file: &Path, conversation: &str, project: &str) -> Result<Self> {
        if let Some(folder) = file.parent() {
            // If there is no folder, opening the file says so.
            let _ = fs::create_dir_all(folder);
        }
        let file = connect(file)?;
        file.execute_batch(include_str!("schema.sql"))?;
        file.execute(
            "INSERT OR IGNORE INTO conversations VALUES (?1, ?2, unixepoch('subsec'))",
            [conversation, project],
        )?;
        Ok(Self {
            file,
            conversation: conversation.to_owned(),
            open: HashMap::new(),
            calls: HashMap::new(),
        })
    }

    /// Writes until nobody is left to say anything, or the conversation has been deleted.
    pub fn write(mut self, told: &Receiver<Entry>) -> Result<()> {
        while let Ok(first) = told.recv() {
            // What came meanwhile goes in at one go, as each go waits for the disk.
            let all = std::iter::once(first).chain(told.try_iter());
            match self.write_all(all) {
                Err(why) if why.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => return Ok(()),
                written => written?,
            }
        }
        Ok(())
    }

    fn write_all(&mut self, entries: impl Iterator<Item = Entry>) -> Result<()> {
        let to = self.file.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for Entry { agent, at, what } in entries {
            let page = Page {
                to: &to,
                conversation: &self.conversation,
                agent: &agent,
                at,
            };
            match what {
                Told::Point(kind, point) => {
                    self.open.remove(&agent);
                    page.add(kind, &point, Some(at))?;
                }
                Told::Break => drop(self.open.remove(&agent)),
                Told::More(kind, words) => match self.open.get(&agent) {
                    Some((open, row)) if *open == kind => page.add_words(*row, &words)?,
                    _ => {
                        let row = page.add(kind, &Point::saying(words), Some(at))?;
                        self.open.insert(agent, (kind, row));
                    }
                },
                Told::Writing(name) => {
                    let row = page.add(WRITING, &Point::named(name), Some(at))?;
                    self.open.insert(agent, (WRITING, row));
                }
                Told::Grew(letters) => {
                    if let Some((WRITING, row)) = self.open.get(&agent) {
                        page.add_letters(*row, letters)?;
                    }
                }
                Told::Called { call, name, given } => {
                    let given = Some(given);
                    let row = page.add(
                        "call",
                        &Point {
                            given,
                            ..Point::named(name)
                        },
                        None,
                    )?;
                    self.calls.insert(call, row);
                }
                Told::Answered { call, answer } => {
                    if let Some(row) = self.calls.remove(&call) {
                        page.answer(row, &answer)?;
                    }
                }
            }
        }
        to.commit()
    }
}

/// Where and when something is written.
struct Page<'a> {
    to: &'a Transaction<'a>,
    conversation: &'a str,
    agent: &'a str,
    at: f64,
}

impl Page<'_> {
    /// Adds a row, and gives its id.
    fn add(&self, kind: &str, point: &Point, ended: Option<f64>) -> Result<i64> {
        let add = "INSERT INTO entries (conversation, agent, kind, name, given, text, failed, began, ended)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
        self.to.prepare_cached(add)?.insert(params![
            self.conversation,
            self.agent,
            kind,
            point.name,
            point.given,
            point.text,
            point.failed,
            self.at,
            ended
        ])
    }

    fn add_words(&self, row: i64, words: &str) -> Result<()> {
        let more = "UPDATE entries SET text = text || ?2, ended = ?3 WHERE id = ?1";
        self.change(more, params![row, words, self.at])
    }

    fn add_letters(&self, row: i64, letters: usize) -> Result<()> {
        let more = "UPDATE entries SET letters = coalesce(letters, 0) + ?2, ended = ?3 WHERE id = ?1";
        self.change(more, params![row, letters as i64, self.at])
    }

    fn answer(&self, row: i64, answer: &Answered) -> Result<()> {
        let over = "UPDATE entries SET text = ?2, pictures = ?3, failed = ?4, ended = ?5 WHERE id = ?1";
        let pictures = answer.pictures as i64;
        self.change(over, params![row, answer.text, pictures, answer.failed, self.at])
    }

    fn change(&self, how: &str, given: impl Params) -> Result<()> {
        self.to.prepare_cached(how)?.execute(given).map(drop)
    }
}

/// Deletes conversations. Without a log there is nothing to do.
pub(super) fn forget(file: &Path, conversations: &[String]) -> Result<()> {
    if !file.exists() {
        return Ok(());
    }
    let mut file = connect(file)?;
    // Otherwise what is deleted could still be read in the file.
    file.pragma_update(None, "secure_delete", true)?;
    let to = file.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for conversation in conversations {
        to.execute("DELETE FROM conversations WHERE id = ?1", [conversation])?;
    }
    to.commit()
}

fn connect(file: &Path) -> Result<Connection> {
    let file = Connection::open(file)?;
    file.busy_timeout(PATIENCE)?;
    file.pragma_update(None, "foreign_keys", true)?;
    // A power cut may cost the last moments of the log, but not the log.
    file.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(file)
}
