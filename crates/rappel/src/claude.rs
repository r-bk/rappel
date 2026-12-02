use std::{
    ffi::OsString,
    fs::{self, File},
    io::Read,
    path::PathBuf,
};

use rustix::fs::{Mode, OFlags};
use serde_json::Value;

use crate::busy;

const CONFIG_VARIABLE: &str = "CLAUDE_CONFIG_DIR";
const CONFIG: &str = ".claude";
const SESSIONS: &str = "sessions";
const FILE_LIMIT: u64 = 64 * 1024;
const INTERACTIVE: &str = "interactive";
const START_FIELD: usize = 19;
const UUID_LENGTH: usize = 36;
const UUID_DASHES: [usize; 4] = [8, 13, 18, 23];

pub fn session(shell: u32) -> Option<String> {
    let leader = busy::leader(shell).filter(|&leader| leader != shell)?;
    let start = start_time(&fs::read(format!("/proc/{leader}/stat")).ok()?)?;
    let dir = config_dir(std::env::var_os(CONFIG_VARIABLE), std::env::var_os("HOME"))?;
    let path = dir.join(SESSIONS).join(format!("{leader}.json"));
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = File::from(rustix::fs::open(&path, flags, Mode::empty()).ok()?);
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT).read_to_end(&mut bytes).ok()?;
    let found = session_in(&bytes, leader, start);
    if found.is_none() {
        tracing::info!(
            path = %path.display(),
            "the sessions file of the Claude Code in a tab names no session that rappel can resume"
        );
    }
    found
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

fn start_time(stat: &[u8]) -> Option<u64> {
    let stat = String::from_utf8_lossy(stat);
    let (_, fields) = stat.rsplit_once(')')?;
    fields.split_whitespace().nth(START_FIELD)?.parse().ok()
}

fn session_in(file: &[u8], pid: u32, start: u64) -> Option<String> {
    let file: Value = serde_json::from_slice(file).ok()?;
    let started = match file.get("procStart")? {
        Value::String(text) => text.parse().ok()?,
        number => number.as_u64()?,
    };
    let id = file.get("sessionId")?.as_str()?;
    let found = file.get("pid")?.as_u64()? == u64::from(pid)
        && started == start
        && file.get("kind")?.as_str()? == INTERACTIVE
        && is_uuid(id);
    found.then(|| id.to_owned())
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
        assert_eq!(
            session_in(&file(42, "\"7518\"", "interactive", ID), 42, 7518),
            Some(ID.to_owned())
        );
        assert_eq!(
            session_in(&file(42, "7518", "interactive", ID), 42, 7518),
            Some(ID.to_owned())
        );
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
