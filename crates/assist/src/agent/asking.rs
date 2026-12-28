//! Starting a program for a single question, by the same lines of JSON that a conversation goes by.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

use super::quiet;

/// How long an answer may take that isn't up to the user.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often is looked whether it is given up.
const BEAT: Duration = Duration::from_millis(100);

/// Whether to wait any longer for an answer that takes the program a moment.
pub(crate) fn soon(since: Duration) -> bool {
    since < PATIENCE
}

/// Writes `lines` to the program, and gives what `read` first makes of one that it says. `None` if it says nothing of
/// use. `waits` is asked again and again whether to wait on after so long.
pub(crate) fn ask_once<T>(
    mut command: Command,
    lines: &[Value],
    waits: impl Fn(Duration) -> bool,
    read: impl FnMut(&Value) -> Option<T>,
) -> Option<T> {
    if command.get_current_dir().is_none() {
        command.current_dir(std::env::temp_dir());
    }
    quiet(&mut command);
    let piped = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = piped.spawn().ok()?;
    let found = converse(&mut child, lines, waits, read);
    // It has said what it was started for. If it is gone already, that is as well.
    let _ = child.kill();
    let _ = child.wait();
    found
}

fn converse<T>(
    child: &mut Child,
    lines: &[Value],
    waits: impl Fn(Duration) -> bool,
    mut read: impl FnMut(&Value) -> Option<T>,
) -> Option<T> {
    // Held on to until the end, as the program ends when nobody can write to it any more.
    let mut input = child.stdin.take()?;
    let output = child.stdout.take()?;
    let (tell, said) = mpsc::channel();
    thread::spawn(move || {
        let lines = BufReader::new(output).lines().map_while(Result::ok);
        let mut lines = lines.filter_map(|line| serde_json::from_str::<Value>(&line).ok());
        lines.all(|line| tell.send(line).is_ok())
    });
    for line in lines {
        writeln!(input, "{line}").ok()?;
    }
    input.flush().ok()?;
    let begun = Instant::now();
    while waits(begun.elapsed()) {
        match said.recv_timeout(BEAT) {
            Ok(line) => match read(&line) {
                None => {}
                found => return found,
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    None
}
