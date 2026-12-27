//! A conversation with Claude Code. The program is the user's own, unmodified and signed in by itself: nothing here sees
//! or keeps a login.
//!
//! - `find`: where it is installed, and whether it is signed in
//! - `lines`: what is written to it; `heard`: what it says
//! - `answers`: what it asks of our tools, and what it gets back

mod answers;
mod find;
mod heard;
mod lines;
#[cfg(test)]
mod tests;

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

use serde_json::Value;

use crate::Tools;
use heard::Line;

pub use find::{find, is_signed_in, sign_in};

/// Something that happened in the conversation.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// What it is doing now, as far as it says so itself.
    Phase(Phase),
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
    /// The answer is complete, or was stopped.
    Done { is_stopped: bool },
    /// Its user has to sign in to it before it can answer.
    SignedOut,
    /// There is no answer, and why.
    Failed(String),
    /// The program has ended, so there is nobody to talk to. With what it said last, if that was a complaint.
    Ended(String),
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
    pub program: PathBuf,
    /// Who it is and how it should answer.
    pub instructions: String,
    pub tools: Arc<dyn Tools>,
}

/// An id for something that is said.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

type Pipe = Arc<Mutex<Option<ChildStdin>>>;

/// The program while it runs. It ends when this is dropped.
pub struct Agent {
    child: Child,
    pipe: Pipe,
}

impl Agent {
    /// Starts the program. `hear` is told what happens, from a thread of its own.
    pub fn start(start: Start, hear: impl Fn(Event) + Send + 'static) -> Result<Self, String> {
        let mut command = Command::new(&start.program);
        command.args(lines::arguments(&start.instructions));
        // Away from the project, so that nothing lying there is read as an instruction.
        command.current_dir(std::env::temp_dir());
        quiet(&mut command);
        let piped = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = piped.spawn().map_err(|e| format!("Couldn't start Claude Code: {e}"))?;
        let (Some(input), Some(output), Some(complaints)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err("Couldn't talk to Claude Code.".to_owned());
        };
        let pipe: Pipe = Arc::new(Mutex::new(Some(input)));
        write(&pipe, &lines::hello())?;
        let said = thread::spawn(move || last_words(complaints));
        let (answering, tools) = (pipe.clone(), start.tools);
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                match heard::read(&line) {
                    Line::Heard(event) => hear(event),
                    Line::Asked(asked) => answer(asked, tools.clone(), answering.clone()),
                    Line::Other => {}
                }
            }
            hear(Event::Ended(said.join().unwrap_or_default()));
        });
        Ok(Self { child, pipe })
    }

    /// Says something to it under an id of its own, from `new_id`. `Event::Taken` tells when it was read: at once, or
    /// between two steps while it works, or after its answer if no step follows.
    pub fn say(&self, id: &str, words: &str) -> Result<(), String> {
        write(&self.pipe, &lines::said(id, words))
    }

    /// Stops the answer it is working on, and drops what it hasn't read yet. The conversation can go on.
    pub fn stop(&self) -> Result<(), String> {
        write(&self.pipe, &lines::stop())
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        // It may be in the middle of an answer nobody waits for any more. If it is gone already, that is as well.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Answers on a thread of its own, as a simulation takes a while and the conversation has to go on.
fn answer(asked: answers::Asked, tools: Arc<dyn Tools>, pipe: Pipe) {
    thread::spawn(move || {
        // If the program is gone, the thread that listens to it says so.
        let _ = write(&pipe, &asked.answered(&*tools));
    });
}

fn write(pipe: &Pipe, line: &Value) -> Result<(), String> {
    let gone = |_| "Claude Code has stopped.".to_owned();
    let mut pipe = pipe.lock().map_err(|_| "Claude Code has stopped.".to_owned())?;
    let input = pipe.as_mut().ok_or("Claude Code has stopped.")?;
    // In one piece, as a line may not be split by another.
    input.write_all(format!("{line}\n").as_bytes()).map_err(gone)?;
    input.flush().map_err(gone)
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
fn quiet(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
