#[cfg(unix)]
use std::{cell::RefCell, env};

use super::*;

#[test]
fn versions_go_by_their_numbers() {
    let read = |said: &str| Version::read(said).map(|version| version.to_string());
    assert_eq!(read("2.1.353 (Claude Code)\n").as_deref(), Some("2.1.353"));
    assert_eq!(read("2.2.0-beta.1 (Claude Code)").as_deref(), Some("2.2.0"));
    assert_eq!(read("codex-cli 0.180.0\n").as_deref(), Some("0.180.0"));
    assert_eq!((read(""), read("oh no")), (None, None));
    let is_new = |kind: Kind, said: &str| Version::read(said).unwrap() >= Version::needed(kind);
    assert!(!is_new(Kind::Claude, "2.1.99") && is_new(Kind::Claude, "2.1.280") && is_new(Kind::Claude, "10.0.0"));
    assert!(!is_new(Kind::Codex, "codex-cli 0.178.2") && is_new(Kind::Codex, "codex-cli 0.179.0"));
    assert!(!is_new(Kind::Gemini, "1.5.9") && is_new(Kind::Gemini, "1.5.30\n"));
}

/// A program that says what `script` says.
#[cfg(unix)]
fn stand_in(name: &str, script: &str) -> PathBuf {
    let file = env::temp_dir().join(format!("ecad-agent-{name}-{}", std::process::id()));
    // The shell writes it: a program that another test starts meanwhile would hold our open file, and Linux refuses
    // to start what is still open for writing.
    let write = ["-c", r#"printf '#!/bin/sh\n%s\n' "$1" > "$0" && chmod 755 "$0""#];
    let mut shell = std::process::Command::new("/bin/sh");
    assert!(shell.args(write).arg(&file).arg(script).status().unwrap().success());
    file
}

#[cfg(unix)]
#[test]
fn what_could_not_be_told_is_not_signed_out() {
    let stands = |name: &str, version: &str, status: &str| {
        let script = format!("case \"$1\" in --version) {version};; auth) {status};; esac");
        let program = stand_in(name, &script);
        let found = super::stands(Kind::Claude, program.clone(), None, Duration::from_millis(1500));
        std::fs::remove_file(&program).unwrap();
        (found, program)
    };
    let new = "echo '2.1.353 (Claude Code)'";
    let (found, program) = stands("in", new, r#"echo '{"loggedIn": true}'"#);
    assert_eq!(found, Standing::SignedIn(program));
    let (found, program) = stands("out", new, r#"echo '{"loggedIn": false}'; exit 1"#);
    assert_eq!(found, Standing::SignedOut(program));
    let (found, _) = stands("old", "echo '2.1.100 (Claude Code)'", "exit 1");
    assert!(matches!(found, Standing::TooOld { has, needs, .. } if has == "2.1.100" && needs == "2.1.280"));
    // One without a version isn't taken for an old one.
    let (found, program) = stands("odd", "exit 1", r#"echo '{"loggedIn": true}'"#);
    assert_eq!(found, Standing::SignedIn(program));
    let (found, _) = stands("strange", new, "echo 'oh no'; exit 1");
    assert!(matches!(found, Standing::Unsure(..)), "{found:?}");
    let begun = std::time::Instant::now();
    let (found, _) = stands("slow", new, "sleep 30");
    assert!(
        matches!(&found, Standing::Unsure(_, why) if why.contains("in time")),
        "{found:?}"
    );
    assert!(begun.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_program_that_does_not_start_is_not_signed_out() {
    let found = stands(Kind::Claude, "/nowhere/claude".into(), None, PATIENCE);
    assert!(matches!(found, Standing::Unsure(_, why) if why.starts_with("Couldn't start")));
}

#[cfg(unix)]
#[test]
fn the_link_is_told_and_giving_up_ends_the_program() {
    let program: PathBuf = stand_in(
        "login",
        r#"[ "$1 $2" = "auth login" ] && "$BROWSER" "https://claude.ai/oauth?a=b" && sleep 1"#,
    );
    let links = RefCell::new(vec![]);
    let done = sign_in(Kind::Claude, &program, None, &AtomicBool::new(false), |link| {
        links.borrow_mut().push(link)
    });
    assert_eq!(done, Ok(()));
    assert_eq!(*links.borrow(), ["https://claude.ai/oauth?a=b"]);
    let left = sign_in(Kind::Claude, &program, None, &AtomicBool::new(true), |_| {});
    assert!(left.is_err());
    std::fs::remove_file(program).unwrap();
}

/// The answers are as version 0.180.0 gives them.
#[cfg(unix)]
#[test]
fn codex_says_how_its_account_stands_and_signs_in() {
    let server = |name: &str, says: &str| {
        let script = format!(
            "[ \"$1\" = --version ] && echo codex-cli 0.180.0 && exit\n\
             while read -r line; do case \"$line\" in {says} esac; done"
        );
        stand_in(&format!("codex-{name}"), &script)
    };
    let look = |name: &str, account: &str| {
        let says = format!(r#"*account/read*) echo '{{"id":"account","result":{account}}}';;"#);
        let program = server(name, &says);
        let found = stands(Kind::Codex, program.clone(), None, Duration::from_secs(5));
        std::fs::remove_file(&program).unwrap();
        (found, program)
    };
    let (found, program) = look("in", r#"{"account":{"type":"chatgpt"},"requiresOpenaiAuth":true}"#);
    assert_eq!(found, Standing::SignedIn(program));
    let (found, program) = look("out", r#"{"account":null,"requiresOpenaiAuth":true}"#);
    assert_eq!(found, Standing::SignedOut(program));
    let (found, program) = look("own", r#"{"account":null,"requiresOpenaiAuth":false}"#);
    assert_eq!(found, Standing::SignedIn(program));
    let (found, _) = look("odd", r#"{}"#);
    assert!(matches!(found, Standing::Unsure(..)), "{found:?}");

    let login = |name: &str, link: &str, success: bool| {
        let says = format!(
            r#"*login/start*) echo '{{"id":"login","result":{{"authUrl":"{link}"}}}}'
            echo '{{"method":"account/login/completed","params":{{"success":{success}}}}}';;"#
        );
        let program = server(name, &says);
        let links = RefCell::new(vec![]);
        let done = sign_in(Kind::Codex, &program, None, &AtomicBool::new(false), |link| {
            links.borrow_mut().push(link)
        });
        std::fs::remove_file(program).unwrap();
        (done.is_ok(), links.into_inner())
    };
    let ours = "https://auth.openai.com/oauth/authorize?a=b";
    assert_eq!(login("login", ours, true), (true, vec![ours.to_owned()]));
    assert_eq!(login("refused", ours, false), (false, vec![ours.to_owned()]));
    assert_eq!(
        login("strange", "https://evil.example/openai.com", true),
        (true, vec![])
    );
}

/// The answers are as version 1.5.30 gives them.
#[cfg(unix)]
#[test]
fn antigravity_says_how_its_login_stands_and_makes_one() {
    let home = env::temp_dir().join(format!("ecad-login-{}", std::process::id()));
    let agy = |name: &str, says: &str| {
        let script = format!(
            "[ \"$1\" = --version ] && echo 1.5.30 && exit\n\
             [ \"$1\" = logout ] && {{ echo \"$HOME\" > out; exit; }}\n\
             while read -r line; do case \"$line\" in {says} esac; done"
        );
        stand_in(&format!("agy-{name}"), &script)
    };
    let look = |name: &str, answer: &str| {
        let program = agy(name, &format!(r#"*session/new*) echo '{{"id":"session",{answer}}}';;"#));
        let found = stands(Kind::Gemini, program.clone(), Some(&home), Duration::from_secs(5));
        std::fs::remove_file(&program).unwrap();
        (found, program)
    };
    let (found, program) = look("in", r#""result":{"sessionId":"s"}"#);
    assert_eq!(found, Standing::SignedIn(program));
    let (found, program) = look("out", r#""error":{"code":-32000,"message":"Authentication required"}"#);
    assert_eq!(found, Standing::SignedOut(program));
    let (found, _) = look("odd", r#""error":{"code":-32603}"#);
    assert!(matches!(found, Standing::Unsure(..)), "{found:?}");

    let login = |name: &str, answer: &str| {
        let program = agy(name, &format!(r#"*authenticate*) echo '{{"id":"login",{answer}}}';;"#));
        let done = sign_in(Kind::Gemini, &program, Some(&home), &AtomicBool::new(false), |_| {});
        std::fs::remove_file(program).unwrap();
        done.is_ok()
    };
    assert!(login("login", r#""result":{}"#) && !login("refused", r#""error":{"code":-32603}"#));

    // It signs out of our folder, and never of the user's own.
    let program = agy("logout", "");
    assert_eq!(sign_out(Kind::Gemini, &program, Some(&home)), Ok(()));
    std::fs::remove_file(&program).unwrap();
    let out = std::fs::read_to_string(home.join("work/out")).unwrap();
    assert_eq!(out.trim(), home.to_string_lossy());
    assert!(sign_out(Kind::Gemini, &program, None).is_err() && sign_out(Kind::Codex, &program, Some(&home)).is_err());
    std::fs::remove_dir_all(home).unwrap();
}
