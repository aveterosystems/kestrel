//! A conversation with an agent. The program is the user's own, unmodified and signed in by itself: nothing here sees
//! or keeps a login.
//!
//! - `claude`, `codex` and `gemini`: how each of them is talked to
//! - `protocol`: what our tools answer by the Model Context Protocol; `serving`: a server for it
//! - `failure`: why there is no answer; `models`: which models there are; `spent`: the tokens it took of them
//! - `asking`: starting a program for a single question

mod asking;
mod claude;
pub(crate) mod codex;
mod failure;
pub(crate) mod gemini;
mod models;
mod protocol;
mod serving;
mod spent;
#[cfg(test)]
pub(crate) mod tests;

use std::{
    io::{BufRead, BufReader, Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, mpsc},
    thread,
};

use serde_json::Value;

use crate::{Answer, Kind, Log, Tools};

pub(crate) use asking::{ask_once, soon};
pub use failure::Failure;
pub use models::{DEFAULT, Model, models};
pub use spent::Spent;

/// Something that happened in the conversation.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// What it is doing now, as far as it says so itself.
    Phase(Phase),
    /// The model that answers from now on, by its name: "Opus 5.5".
    Model(String),
    /// It has read what was said to it under this id, and works on it from now on.
    Taken(String),
    /// It won't read what was said to it under this id any more.
    Dropped(String),
    /// More of what it is thinking, in its own summary.
    Thought(String),
    /// More words of the answer.
    Words(String),
    /// The words after this begin a new paragraph.
    Paragraph,
    /// It begins to write what this tool is to be given, which can take minutes. Only Claude Code says so.
    Calls(String),
    /// So many letters more of that.
    CallGrew(usize),
    /// It searches the web for these words. The id tells the search from others on their way.
    Searches { id: String, words: String },
    /// The addresses that a search gave, as they stand in its answer.
    Found { id: String, addresses: Vec<String> },
    /// What the conversation has taken of each model so far. It comes before the end of an answer. Only that of Claude Code is
    /// read.
    Spent(Vec<Spent>),
    /// The answer is complete, or was stopped.
    Done { is_stopped: bool },
    /// There is no answer, and why.
    Failed(Failure),
    /// The program has ended, so there is nobody to talk to. This is why, if an answer was still to come.
    Ended(Failure),
}

/// What it is doing between the pieces of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The program is starting. It says nothing before it has read the first question.
    Starting,
    /// The question is on its way to the model.
    Asked,
    Thinking,
    /// The model couldn't be reached, and it tries again.
    Offline,
    /// The model turned it away for now, and it tries again.
    Busy,
}

/// What an agent is started with.
pub struct Start {
    pub kind: Kind,
    pub program: PathBuf,
    /// Who it is and how it should answer.
    pub instructions: String,
    pub tools: Arc<dyn Tools>,
    /// Without one the program keeps nothing of the conversation. It is of no use to one that never does.
    pub session: Option<Session>,
    pub choice: Choice,
    /// The folder for its own login, of a kind that has one.
    pub home: Option<PathBuf>,
    /// It may use its own web search. It gets titles and addresses from that, and opens none.
    pub may_search: bool,
    /// Where all it is told, says and does is written down.
    pub log: Option<Log>,
}

/// Where the program keeps the conversation, to go on with it another time.
#[derive(Clone, Debug)]
pub struct Session {
    /// It runs in this folder, and keeps the conversation under the folder's name.
    pub folder: PathBuf,
    /// From `new_id`.
    pub id: String,
    /// It goes on with one that it has kept. If it doesn't have it any more, that is `Failure::Forgotten`.
    pub is_old: bool,
}

/// Which model answers, and how much effort it takes. What isn't chosen is left to the program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// An id for something that is said.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// How one kind of agent is talked to, a line of JSON at a time.
trait Speaker: Send {
    /// Gives the program what it is started with.
    fn prepare(&self, command: &mut Command);

    /// What is written before anything is asked.
    fn greet(&mut self) -> Vec<Value>;

    /// Where it can write at any time, without having been told something.
    fn connect(&mut self, _lines: &mpsc::Sender<Value>) {}

    fn say(&mut self, id: &str, words: &str) -> Vec<Value>;

    fn stop(&mut self) -> Vec<Value>;

    /// Reads a line. What it doesn't know it leaves out, as each version of a program says more.
    fn read(&mut self, line: &str) -> Vec<Heard>;
}

/// What a line of the program comes to.
enum Heard {
    Event(Event),
    /// This is to be written to it.
    Reply(Value),
    /// It wants something of our tools. This works out the line that answers it, which can take long.
    Use(Answering),
    /// It isn't to be talked to any more, and why.
    Over(Failure),
}

type Answering = Box<dyn FnOnce(&dyn Tools) -> Value + Send>;

/// What is said to the program, in the order it is said. A thread of its own writes it, so that nobody waits for a
/// program that is slow to read.
struct Conversation {
    speaker: Box<dyn Speaker>,
    lines: mpsc::Sender<Value>,
}

impl Conversation {
    /// Has the lines written that `say` gives. This fails if the program is gone.
    fn write(&mut self, say: impl FnOnce(&mut dyn Speaker) -> Vec<Value>) -> Result<(), Failure> {
        let mut lines = say(&mut *self.speaker).into_iter();
        lines.try_for_each(|line| self.lines.send(line).map_err(|_| gone()))
    }

    /// Reads a line, and has written at once what it is answered with. The rest is left to do.
    fn read(&mut self, line: &str) -> Vec<Heard> {
        let (replies, rest): (Vec<_>, _) = self
            .speaker
            .read(line)
            .into_iter()
            .partition(|heard| matches!(heard, Heard::Reply(_)));
        for reply in replies {
            if let Heard::Reply(line) = reply {
                // If the program is gone, the thread that listens to it says so.
                let _ = self.lines.send(line);
            }
        }
        rest
    }
}

/// The program while it runs. It ends when this is dropped.
pub struct Agent {
    child: Child,
    conversation: Arc<Mutex<Conversation>>,
    log: Option<Log>,
}

impl Agent {
    /// Starts the program. `hear` is told what happens, from a thread of its own.
    pub fn start(mut start: Start, hear: impl Fn(Event) + Send + 'static) -> Result<Self, Failure> {
        let log = start.log.take();
        if let Some(log) = &log {
            log.started(&start);
            start.tools = log.tools(start.tools);
        }
        let heard_by = log.clone();
        let hear = move |event| {
            heard_by.iter().for_each(|log| log.heard(&event));
            hear(event);
        };
        let mut command = Command::new(&start.program);
        // Away from the project, so that nothing lying there is read as an instruction.
        let kept = start.session.as_ref().map(|session| session.folder.clone());
        command.current_dir(kept.unwrap_or_else(std::env::temp_dir));
        let tools = start.tools.clone();
        let mut speaker: Box<dyn Speaker> = match start.kind {
            Kind::Claude => Box::new(claude::Claude::new(start)),
            Kind::Codex => Box::new(codex::Codex::new(start)),
            Kind::Gemini => Box::new(gemini::Gemini::new(start)?),
        };
        speaker.prepare(&mut command);
        let (child, input, output, complaints) = open(command)?;
        let lines = writer(input);
        speaker.connect(&lines);
        let conversation = Arc::new(Mutex::new(Conversation { speaker, lines }));
        // If it is gone already, the thread that listens to it says why.
        let _ = locked(&conversation).and_then(|mut to| to.write(|speaker| speaker.greet()));
        let said = thread::spawn(move || last_words(complaints));
        let to = conversation.clone();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let Ok(heard) = locked(&to).map(|mut to| to.read(&line)) else {
                    break;
                };
                for heard in heard {
                    match heard {
                        Heard::Event(event) => hear(event),
                        Heard::Use(answer) => work_out(answer, to.clone(), tools.clone()),
                        Heard::Over(why) => return hear(Event::Ended(why)),
                        Heard::Reply(_) => {}
                    }
                }
            }
            hear(Event::Ended(Failure::ended(said.join().unwrap_or_default())));
        });
        Ok(Self {
            child,
            conversation,
            log,
        })
    }

    /// Says something to it under an id of its own, from `new_id`. `Event::Taken` tells when it was read: at once, or
    /// between two steps while it works, or after its answer if no step follows. If the program is gone,
    /// `Event::Failed` or `Event::Ended` tells why.
    pub fn say(&self, id: &str, words: &str) {
        self.log.iter().for_each(|log| log.said(words));
        let _ = locked(&self.conversation).and_then(|mut to| to.write(|speaker| speaker.say(id, words)));
    }

    /// Stops the answer it is working on, and drops what it hasn't read yet. The conversation can go on.
    pub fn stop(&self) -> Result<(), Failure> {
        locked(&self.conversation)?.write(|speaker| speaker.stop())
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        // It may be in the middle of an answer nobody waits for any more. If it is gone already, that is as well.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Works out what a tool gives on a thread of its own, as a simulation takes a while and the conversation has to go on.
fn work_out(answer: Answering, to: Arc<Mutex<Conversation>>, tools: Arc<dyn Tools>) {
    thread::spawn(move || {
        let line = answer(&*tools);
        // If the program is gone, the thread that listens to it says so.
        let _ = locked(&to).and_then(|mut to| to.write(|_| vec![line]));
    });
}

/// A tool that fails takes nothing down with it, and the agent is told.
fn use_tool(tools: &dyn Tools, name: &str, given: &Value) -> Result<Answer, String> {
    let answer = catch_unwind(AssertUnwindSafe(|| tools.answer(name, given)));
    answer.unwrap_or_else(|_| Err("This tool failed. Don't use it again for this question.".to_owned()))
}

fn locked(conversation: &Mutex<Conversation>) -> Result<MutexGuard<'_, Conversation>, Failure> {
    conversation.lock().map_err(|_| gone())
}

/// Starts it with all it says and is told going through us.
fn open(mut command: Command) -> Result<(Child, ChildStdin, ChildStdout, ChildStderr), Failure> {
    quiet(&mut command);
    let piped = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = piped.spawn().map_err(|e| not_started(&e))?;
    match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
        (Some(input), Some(output), Some(complaints)) => Ok((child, input, output, complaints)),
        _ => Err(gone()),
    }
}

/// Writes each line that it is sent, until the program is gone or nobody is left to send one.
fn writer(mut input: ChildStdin) -> mpsc::Sender<Value> {
    let (send, lines) = mpsc::channel::<Value>();
    thread::spawn(move || {
        for line in lines {
            let written = input.write_all(format!("{line}\n").as_bytes());
            if written.and_then(|()| input.flush()).is_err() {
                return;
            }
        }
    });
    send
}

fn gone() -> Failure {
    Failure::Ended(String::new())
}

fn not_started(why: &std::io::Error) -> Failure {
    match why.kind() {
        std::io::ErrorKind::NotFound => Failure::Missing,
        _ => Failure::Other(why.to_string()),
    }
}

/// The last line of what it complained of.
fn last_words(mut complaints: impl Read) -> String {
    let mut all = Vec::new();
    // What was read before an error is still worth showing.
    let _ = complaints.read_to_end(&mut all);
    let all = String::from_utf8_lossy(&all);
    let last = all.lines().map(str::trim).rfind(|line| !line.is_empty());
    last.unwrap_or_default().to_owned()
}

/// Without a console window on Windows.
pub(crate) fn quiet(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
