use std::{
    ffi::OsString,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use rustix::fs::{Mode, OFlags};
use serde_json::Value;

use crate::busy;

pub mod activity;
pub mod report;
mod running;
pub mod settings;

const CONFIG_VARIABLE: &str = "CLAUDE_CONFIG_DIR";
const CONFIG: &str = ".claude";
const SESSIONS: &str = "sessions";
const PROJECTS: &str = "projects";
const TRANSCRIPT: &str = "jsonl";
const FILE_LIMIT: u64 = 64 * 1024;
const INTERACTIVE: &str = "interactive";
const START_FIELD: usize = 19;
const UUID_LENGTH: usize = 36;
const UUID_DASHES: [usize; 4] = [8, 13, 18, 23];
const RESUME: &str = "claude --resume";
pub const RESUME_WAIT: Duration = Duration::from_secs(10);
pub const RESUME_HOLD: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub name: Option<String>,
}

pub fn session(shell: u32) -> Option<Session> {
    let leader = busy::leader(shell).filter(|&leader| leader != shell)?;
    let start = start_time(&fs::read(format!("/proc/{leader}/stat")).ok()?)?;
    let dir = config_dir(std::env::var_os(CONFIG_VARIABLE), std::env::var_os("HOME"))?;
    let path = dir.join(SESSIONS).join(format!("{leader}.json"));
    let found = session_in(&read_small(&path)?, leader, start);
    if found.is_none() {
        tracing::info!(
            path = %path.display(),
            "the sessions file of the Claude Code in a pane names no session that rappel can resume"
        );
    }
    found
}

pub fn has_conversation(id: &str) -> bool {
    let Some(dir) = config_dir(std::env::var_os(CONFIG_VARIABLE), std::env::var_os("HOME")) else {
        return false;
    };
    let projects = dir.join(PROJECTS);
    let found = conversation_in(&projects, id);
    if !found {
        tracing::warn!(
            session = %id,
            dir = %projects.display(),
            "Claude Code keeps no conversation of the session of a restored pane, so rappel does not resume it"
        );
    }
    found
}

pub fn resume_command(id: &str, prompt: Option<&str>) -> Option<String> {
    let prompt = prompt.map(|text| format!(" -- {}", quoted(text)));
    is_uuid(id).then(|| format!("{RESUME} {id}{}\r", prompt.unwrap_or_default()))
}

pub fn quoted(text: &str) -> String {
    let mut quoted = String::new();
    let mut open = false;
    for character in text.chars() {
        let escaped = matches!(character, '\'' | '\\');
        if escaped == open {
            quoted.push('\'');
            open = !open;
        }
        if escaped {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    if open {
        quoted.push('\'');
    }
    quoted
}

pub fn is_uuid(text: &str) -> bool {
    text.len() == UUID_LENGTH
        && text.bytes().enumerate().all(|(at, byte)| {
            if UUID_DASHES.contains(&at) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn config_dir(variable: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    match variable.filter(|dir| !dir.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)).filter(|dir| dir.is_absolute()),
        None => home
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .map(|home| home.join(CONFIG)),
    }
}

fn read_small(path: &Path) -> Option<Vec<u8>> {
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = File::from(rustix::fs::open(path, flags, Mode::empty()).ok()?);
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn start_time(stat: &[u8]) -> Option<u64> {
    let stat = String::from_utf8_lossy(stat);
    let (_, fields) = stat.rsplit_once(')')?;
    fields.split_whitespace().nth(START_FIELD)?.parse().ok()
}

fn proc_start(file: &Value) -> Option<u64> {
    match file.get("procStart")? {
        Value::String(text) => text.parse().ok(),
        number => number.as_u64(),
    }
}

fn conversation_in(projects: &Path, id: &str) -> bool {
    let name = Path::new(id).with_extension(TRANSCRIPT);
    let found =
        |dir: fs::DirEntry| fs::metadata(dir.path().join(&name)).is_ok_and(|file| file.is_file());
    is_uuid(id) && fs::read_dir(projects).is_ok_and(|dirs| dirs.flatten().any(found))
}

fn session_in(file: &[u8], pid: u32, start: u64) -> Option<Session> {
    let file: Value = serde_json::from_slice(file).ok()?;
    let started = proc_start(&file)?;
    let id = file.get("sessionId")?.as_str()?;
    let found = file.get("pid")?.as_u64()? == u64::from(pid)
        && started == start
        && file.get("kind")?.as_str()? == INTERACTIVE
        && is_uuid(id);
    let name = file.get("name").and_then(Value::as_str).map(str::to_owned);
    found.then(|| Session {
        id: id.to_owned(),
        name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";

    fn file(pid: u32, start: &str, kind: &str, id: &str) -> Vec<u8> {
        format!(
            r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/home/me","procStart":{start},"version":"2.1.334","kind":"{kind}","status":"idle"}}"#
        )
        .into_bytes()
    }

    // Exercises the session that rappel takes from a sessions file.
    // Simulates the file of the Claude Code that leads the tab, with its
    // start time as a string, as Claude Code 2.1.334 writes it, and as a
    // number.
    #[test]
    fn takes_the_session_of_the_claude_code_that_leads_the_tab() {
        let id = |file: &[u8]| session_in(file, 42, 7518).map(|session| session.id);
        assert_eq!(
            id(&file(42, "\"7518\"", "interactive", ID)),
            Some(ID.to_owned())
        );
        assert_eq!(
            id(&file(42, "7518", "interactive", ID)),
            Some(ID.to_owned())
        );
    }

    // Exercises the name of the session, which only the log shows.
    // Simulates the file of a session that the user named, as Claude Code
    // 2.1.335 writes it, one of a session without a name, and one whose
    // name is not text.
    #[test]
    fn takes_the_name_of_the_session_when_the_file_has_one() {
        let named = |name: &str| {
            let mut text = file(42, "\"7518\"", "interactive", ID);
            text.pop();
            text.extend_from_slice(format!(r#","name":{name},"nameSource":"user"}}"#).as_bytes());
            session_in(&text, 42, 7518).map(|session| session.name)
        };
        // A name in the file comes with the session.
        assert_eq!(
            named(r#""prometheus""#),
            Some(Some("prometheus".to_owned()))
        );
        // A file without one, or with a name that is not text, still
        // gives the session.
        let unnamed = session_in(&file(42, "\"7518\"", "interactive", ID), 42, 7518);
        assert_eq!(unnamed.map(|session| session.name), Some(None));
        assert_eq!(named("7"), Some(None));
    }

    // Exercises the checks of a sessions file.
    // Simulates a file of another process, one of a process that reused
    // the pid, one of a session that is not interactive, one whose id is
    // not a UUID and could hold shell syntax, and files that are not the
    // JSON that rappel expects.
    #[test]
    fn takes_no_session_from_a_file_that_does_not_match() {
        // Another pid, or the same pid with another start, is another
        // process.
        assert_eq!(
            session_in(&file(43, "\"7518\"", "interactive", ID), 42, 7518),
            None
        );
        assert_eq!(
            session_in(&file(42, "\"7519\"", "interactive", ID), 42, 7518),
            None
        );
        // A session of another kind is not the one the user runs.
        assert_eq!(
            session_in(&file(42, "\"7518\"", "background", ID), 42, 7518),
            None
        );
        // An id that is not a UUID is never taken.
        let typed = "x; rm -rf ~";
        assert_eq!(
            session_in(&file(42, "\"7518\"", "interactive", typed), 42, 7518),
            None
        );
        // Text that is not JSON, or lacks a field, gives none.
        assert_eq!(session_in(b"not json", 42, 7518), None);
        assert_eq!(session_in(br#"{"pid":42}"#, 42, 7518), None);
        assert_eq!(
            session_in(&file(42, "\"soon\"", "interactive", ID), 42, 7518),
            None
        );
    }

    // Exercises the ids that rappel types after `claude --resume`.
    // Simulates a UUID in lower and upper case, one cut short, one with a
    // letter that is not hexadecimal, and one with its dashes moved.
    #[test]
    fn accepts_only_a_uuid_as_a_session_id() {
        assert!(is_uuid(ID));
        assert!(is_uuid(&ID.to_uppercase()));
        assert!(!is_uuid(&ID[..35]));
        assert!(!is_uuid("0b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5g"));
        assert!(!is_uuid("0b6f3c1e2-d4a-4f8b-9c7d-5e1a2b3c4d5e"));
        assert!(!is_uuid(""));
    }

    // Exercises the command that a restored tab types.
    // Simulates the session of a tab that ran Claude Code, and ids that a
    // store changed by hand could hold.
    #[test]
    fn types_claude_resume_with_the_session_and_enter() {
        assert_eq!(
            resume_command(ID, None),
            Some(format!("claude --resume {ID}\r"))
        );
        // An id that is not a UUID types nothing.
        assert_eq!(resume_command("x; rm -rf ~", None), None);
        assert_eq!(resume_command("", Some("go on")), None);
    }

    // Exercises the first prompt that a restored tab types after the
    // session.
    // Simulates a prompt of plain words, one that starts with a dash, one
    // with a quote, one that starts with a quote and ends with a
    // backslash, one of two quotes, and one with characters that a shell
    // expands outside quotes.
    #[test]
    fn types_the_prompt_in_single_quotes() {
        // The prompt follows --, in single quotes.
        assert_eq!(
            resume_command(ID, Some("go on")),
            Some(format!("claude --resume {ID} -- 'go on'\r"))
        );
        // A prompt that starts with a dash is no option after --.
        assert_eq!(
            resume_command(ID, Some("-1 go on")),
            Some(format!("claude --resume {ID} -- '-1 go on'\r"))
        );
        // A quote goes outside the single quotes, escaped.
        assert_eq!(quoted("it's"), r"'it'\''s'");
        // No quote closes right before another opens, which zsh with
        // RC_QUOTES reads as a quote inside the string.
        assert_eq!(quoted(r"'a\"), r"\''a'\\");
        assert_eq!(quoted("''"), r"\'\'");
        // Expansions stay inside the single quotes.
        assert_eq!(quoted("$HOME `id` !! *"), "'$HOME `id` !! *'");
    }

    // Exercises the quoted prompt in a shell.
    // Simulates /bin/sh reading the quoted text of prompts with quotes,
    // backslashes, expansions, a leading dash and non-ASCII text, as the
    // shell of a restored tab reads the typed command.
    #[test]
    fn quotes_the_prompt_as_one_word_for_the_shell() {
        for text in [
            "go on",
            "it's",
            r"'a\",
            "''",
            r#"a\'b\\c"d"#,
            "$HOME `id` $(id) !! * ~ ;|&",
            "-1 go on",
            "caf\u{e9} \u{1f600}",
        ] {
            // The shell prints its first argument between brackets, and
            // the number of its arguments.
            let script = format!("set -- {}; printf '[%s] %s' \"$1\" \"$#\"", quoted(text));
            let output = std::process::Command::new("/bin/sh")
                .args(["-c", &script])
                .env_clear()
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                format!("[{text}] 1")
            );
        }
    }

    // Exercises the conversation that a resumed session needs.
    // Simulates the projects directory of Claude Code with the transcript
    // of a session in one of two projects, a session that nobody typed
    // into and that has none, a file named after an id that is not a UUID,
    // a directory named like a transcript, and no projects directory.
    #[test]
    fn finds_the_conversation_of_a_session_in_any_project() {
        let dir = std::env::temp_dir().join(format!("rappel-claude-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let projects = dir.join(PROJECTS);
        let (home, work) = (projects.join("-home-me"), projects.join("-home-me-work"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&work).unwrap();
        // The transcript of a session in the second project is found.
        fs::write(work.join(format!("{ID}.jsonl")), "").unwrap();
        assert!(conversation_in(&projects, ID));
        // A session without a transcript has no conversation.
        assert!(!conversation_in(
            &projects,
            "1b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e"
        ));
        // An id that is not a UUID is not looked up.
        fs::write(home.join("x.jsonl"), "").unwrap();
        assert!(!conversation_in(&projects, "x"));
        // A directory is not a transcript.
        let named = "2b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
        fs::create_dir_all(home.join(format!("{named}.jsonl"))).unwrap();
        assert!(!conversation_in(&projects, named));
        // Without the projects directory there is no conversation.
        fs::remove_dir_all(&dir).unwrap();
        assert!(!conversation_in(&projects, ID));
    }

    // Exercises the config directory of Claude Code.
    // Simulates CLAUDE_CONFIG_DIR set to an absolute path, to a relative
    // one, empty, and unset with and without HOME.
    #[test]
    fn finds_the_config_directory_of_claude_code() {
        let some = |text: &str| Some(OsString::from(text));
        // An absolute CLAUDE_CONFIG_DIR is the directory.
        assert_eq!(
            config_dir(some("/opt/claude"), some("/home/me")),
            Some(PathBuf::from("/opt/claude"))
        );
        // A relative one names no directory that rappel knows.
        assert_eq!(config_dir(some("claude"), some("/home/me")), None);
        // Empty or unset, the directory is .claude in the home directory.
        assert_eq!(
            config_dir(some(""), some("/home/me")),
            Some(PathBuf::from("/home/me/.claude"))
        );
        assert_eq!(
            config_dir(None, some("/home/me")),
            Some(PathBuf::from("/home/me/.claude"))
        );
        assert_eq!(config_dir(None, None), None);
    }

    // Exercises the start time read from the stat of a process.
    // Simulates the stat of a process whose name holds a parenthesis and
    // spaces, and a stat cut short.
    #[test]
    fn reads_the_start_time_after_the_name_of_the_process() {
        let stat =
            b"42 (a) b c) S 1 42 42 34816 42 4194560 100 0 0 0 1 2 0 0 20 0 9 0 7518 1000 10";
        assert_eq!(start_time(stat), Some(7518));
        assert_eq!(start_time(b"42 (claude) S 1 42"), None);
    }
}
