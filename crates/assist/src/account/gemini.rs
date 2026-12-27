//! What Antigravity says of the login it has in our folder, and having it make that login and end it.

use std::{
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde_json::{Value, json};

use super::{PATIENCE, running::run};
use crate::{
    Kind,
    agent::{ask_once, gemini::lines},
    home::Home,
};

const LOGIN: &str = "login";
/// What it answers when a conversation needs a login first.
const NEEDS_LOGIN: i64 = -32000;

/// It has no question for this, but begins a conversation only for somebody who is signed in. Nothing is said in it.
pub(super) fn is_signed_in(program: &Path, home: Option<&Path>, patience: Duration) -> Result<bool, String> {
    let home = Home::open(home)?;
    let ask = [lines::hello(), lines::bare_session(&home.work())];
    let answer = |line: &Value| (line["id"] == lines::SESSION).then(|| line.clone());
    let said = ask_once(conversation(program, &home), &ask, |since| since < patience, answer);
    match said {
        Some(said) if said["result"]["sessionId"].is_string() => Ok(true),
        Some(said) if said["error"]["code"] == NEEDS_LOGIN => Ok(false),
        _ => Err("Antigravity didn't say whether you're signed in.".to_owned()),
    }
}

/// Has it sign its user in. It opens the page in the browser itself, and hears itself when that is done.
pub(super) fn sign_in(program: &Path, home: Option<&Path>, given_up: &AtomicBool) -> Result<(), String> {
    let home = Home::open(home)?;
    let request = lines::request(LOGIN, "authenticate", &json!({ "methodId": "oauth-personal" }));
    let is_in = ask_once(
        conversation(program, &home),
        &[lines::hello(), request],
        |_| !given_up.load(Ordering::Relaxed),
        |line| (line["id"] == LOGIN).then(|| line.get("error").cloned()),
    );
    match is_in {
        Some(None) => Ok(()),
        // It says what stood in the way, such as that there is no browser.
        Some(Some(why)) => {
            let why = why["message"]
                .as_str()
                .and_then(|why| why.lines().next())
                .unwrap_or_default();
            Err(format!("Signing in didn't finish. Antigravity said: {why}"))
        }
        None => Err("Signing in didn't finish. Try again.".to_owned()),
    }
}

pub(super) fn sign_out(program: &Path, home: Option<&Path>) -> Result<(), String> {
    let home = Home::open(home)?;
    match run(Kind::Gemini, home.command(program, &["logout"]), PATIENCE)? {
        (true, _) => Ok(()),
        _ => Err("Antigravity couldn't sign you out.".to_owned()),
    }
}

fn conversation(program: &Path, home: &Home) -> Command {
    let mut command = Command::new(program);
    home.converse(&mut command);
    command
}
