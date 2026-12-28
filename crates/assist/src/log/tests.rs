use std::{
    fs,
    time::{Duration, Instant},
};

use rusqlite::Connection;

use super::*;
use crate::{Failure, Phase, agent::tests::Counter, new_id};

/// A folder with a log in it, which goes afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-log-{}", new_id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn file(&self) -> PathBuf {
        self.0.join("log.db")
    }

    fn log(&self, conversation: &str) -> Log {
        let trouble = |why| panic!("{why}");
        Log::open(
            self.file(),
            conversation.to_owned(),
            Path::new("/board"),
            "1.2",
            trouble,
        )
    }

    /// The first column of what a question to the log gives, once there are so many rows.
    fn ask(&self, question: &str, count: usize) -> Vec<String> {
        let began = Instant::now();
        loop {
            let rows = self.rows(question).unwrap_or_default();
            if rows.len() == count {
                return rows;
            }
            assert!(began.elapsed() < Duration::from_secs(10), "{question}: {rows:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn rows(&self, question: &str) -> rusqlite::Result<Vec<String>> {
        let file = Connection::open(self.file())?;
        file.busy_timeout(Duration::from_secs(5))?;
        file.prepare(question)?.query_map([], |row| row.get(0))?.collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn words_go_together_and_a_call_has_its_answer() {
    let folder = Folder::new();
    let log = folder.log("a");
    let words = |words: &str| log.heard(&Event::Words(words.to_owned()));
    log.said("Draw it");
    log.heard(&Event::Phase(Phase::Asked));
    log.heard(&Event::Paragraph);
    words("I'm ");
    words("drawing.");
    log.heard(&Event::Calls("count".to_owned()));
    log.heard(&Event::CallGrew(40));
    // Another agent at the same time doesn't break it off.
    log.beside("3D model".to_owned())
        .heard(&Event::Words("Mine".to_owned()));
    log.heard(&Event::CallGrew(2));
    let tools = log.tools(Arc::new(Counter));
    let vias = tools.answer("count", &json!({ "seen": true, "what": "vias" })).unwrap();
    assert_eq!((&*vias.text, vias.pictures.len()), ("vias: 183", 2));
    assert!(tools.answer("count", &json!({ "what": "Ω" })).is_err());
    log.heard(&Event::Paragraph);
    words("There.");
    log.heard(&Event::Failed(Failure::Busy));
    log.note("Accepted");
    let seen = folder.ask(
        "SELECT concat_ws('|', agent, kind, name, given, text, failed, letters, pictures) FROM entries ORDER BY id",
        10,
    );
    let wanted = [
        "main|message|Draw it|0",
        "main|phase|Asked|0",
        "main|answer|I'm drawing.|0",
        "main|writing|count|0|42",
        "3D model|answer|Mine|0",
        r#"main|call|count|{"seen":true,"what":"vias"}|vias: 183|0|2"#,
        r#"main|call|count|{"what":"Ω"}|Nothing of the kind. Ask for vias.|1|0"#,
        "main|answer|There.|0",
        "main|end|failed|Busy|1",
        "main|note|Accepted|0",
    ];
    assert_eq!(seen, wanted);
    let tools = "SELECT concat_ws('|', name, calls, failed, unfinished) FROM tools";
    assert_eq!(folder.ask(tools, 1), ["count|2|1|0"]);
}

/// Something that took long is no silence, also when shorter things went on beside it.
#[test]
fn the_timeline_shows_where_nothing_went_on() {
    let folder = Folder::new();
    drop(folder.log("a"));
    folder.ask("SELECT id FROM conversations", 1);
    let file = Connection::open(folder.file()).unwrap();
    let add = "INSERT INTO entries (conversation, agent, kind, began, ended) VALUES ('a', 'main', ?1, ?2, ?3)";
    let all = [
        ("message", 0., Some(0.)),
        ("writing", 3., Some(100.)),
        ("phase", 10., Some(10.)),
        ("call", 130., None),
        ("phase", 131., Some(131.)),
    ];
    for (kind, began, ended) in all {
        file.execute(add, rusqlite::params![kind, began, ended]).unwrap();
    }
    let seen = folder.ask("SELECT concat_ws('|', kind, silence, seconds) FROM timeline", 5);
    // The first has nothing before it, and the call never ended.
    assert_eq!(
        seen,
        [
            "message|0.0",
            "writing|3.0|97.0",
            "phase|0.0|0.0",
            "call|30.0",
            "phase|1.0|0.0"
        ]
    );
}

#[test]
fn what_is_deleted_is_gone_from_the_file_and_stays_away() {
    let folder = Folder::new();
    // Without a log there is nothing to delete, and none is made.
    Log::forget(&folder.file(), &["a".to_owned()]).unwrap();
    assert!(!folder.file().exists());
    let (one, other) = (folder.log("a"), folder.log("b"));
    one.said("Secret board");
    other.said("Another board");
    folder.ask("SELECT text FROM entries", 2);
    Log::forget(&folder.file(), &["a".to_owned()]).unwrap();
    one.said("Secret afterthought");
    other.said("More");
    assert_eq!(
        folder.ask("SELECT text FROM entries ORDER BY id", 2),
        ["Another board", "More"]
    );
    assert_eq!(folder.ask("SELECT id FROM conversations", 1), ["b"]);
    let bytes = fs::read(folder.file()).unwrap();
    let has = |words: &str| bytes.windows(words.len()).any(|part| part == words.as_bytes());
    assert!(has("Another board") && !has("Secret"));
}

#[test]
fn a_file_that_is_no_log_is_told_once_and_stops_nothing() {
    let folder = Folder::new();
    fs::write(folder.file(), "This is a letter and no database.".repeat(40)).unwrap();
    let (tell, told) = mpsc::channel();
    let trouble = move |why| tell.send(why).unwrap();
    let log = Log::open(folder.file(), "a".to_owned(), Path::new("/board"), "1.2", trouble);
    log.said("Anyone there?");
    assert!(
        told.recv_timeout(Duration::from_secs(10))
            .unwrap()
            .contains("not a database")
    );
    log.said("Still here");
    let tools = log.tools(Arc::new(Counter));
    assert!(tools.answer("count", &json!({ "what": "vias" })).is_ok());
}

/// A program that says what Claude Code said once, through all that an agent goes through.
#[cfg(unix)]
#[test]
fn an_agent_is_written_down_from_its_start() {
    use std::os::unix::fs::PermissionsExt;

    use crate::{Agent, Choice, Kind};

    let folder = Folder::new();
    let (program, said) = (folder.0.join("claude"), folder.0.join("said"));
    fs::write(&said, include_str!("../agent/claude/steered.jsonl")).unwrap();
    // It waits for the greeting and the question first.
    let script = format!("#!/bin/sh\nread -r _\nread -r _\ncat '{}'\nread -r _\n", said.display());
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let start = Start {
        kind: Kind::Claude,
        program,
        instructions: "Be brief.".to_owned(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice {
            model: Some("opus".to_owned()),
            effort: None,
        },
        home: None,
        may_search: false,
        log: Some(folder.log("a")),
    };
    let agent = Agent::start(start, |_| {}).unwrap();
    agent.say(&new_id(), "Which fruit?");
    let seen = folder.ask(
        "SELECT concat_ws('|', kind, name, text, letters) FROM entries WHERE kind <> 'phase' ORDER BY id",
        5,
    );
    let wanted = [
        "start|Claude Code|Be brief.",
        "message|Which fruit?",
        "writing|slow|17",
        "answer|BANANA",
        "end|done",
    ];
    assert_eq!(seen, wanted);
    let given = folder.ask("SELECT given FROM entries WHERE kind = 'start'", 1);
    assert!(given[0].contains(r#""version":"1.2""#) && given[0].contains(r#""model":"opus""#));
}
