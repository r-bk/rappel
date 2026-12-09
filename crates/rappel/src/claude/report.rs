use std::{
    env,
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
};

use rappel_store::{ClaudeLimits, ClaudeStore, ClaudeWindow};
use serde_json::{Map, Value};

use crate::{
    claude::{
        CONFIG_VARIABLE, SESSIONS, config_dir, is_uuid,
        running::{PROC, Running, running},
    },
    errors::CommandError,
};

pub(super) const RUNTIME_VARIABLE: &str = "XDG_RUNTIME_DIR";
const FILES: &str = "rappel";
const STORE: &str = "claude.db";
const INPUT_LIMIT: u64 = 16 * 1024 * 1024;
const LONGEST_AGENT: usize = 64;

enum Change {
    Start(String, String),
    Stop(String, String),
    End(String),
    Keep(Vec<String>),
    Limits(ClaudeLimits),
}

pub fn run() -> Result<(), CommandError<'static>> {
    let mut input = Vec::new();
    std::io::stdin()
        .take(INPUT_LIMIT)
        .read_to_end(&mut input)
        .map_err(|error| CommandError::ClaudeUnreadable { error })?;
    let Some(path) = store_path(env::var_os(RUNTIME_VARIABLE)) else {
        return Ok(());
    };
    let sessions =
        config_dir(env::var_os(CONFIG_VARIABLE), env::var_os("HOME")).map(|dir| dir.join(SESSIONS));
    keep(&path, &input, || {
        running(Path::new(PROC), sessions.as_deref())
    })
}

pub(super) fn store_path(runtime: Option<OsString>) -> Option<PathBuf> {
    let runtime = PathBuf::from(runtime?);
    runtime
        .is_absolute()
        .then(|| runtime.join(FILES).join(STORE))
}

fn keep(
    path: &Path,
    input: &[u8],
    sessions: impl FnOnce() -> Running,
) -> Result<(), CommandError<'static>> {
    let Ok(Value::Object(report)) = serde_json::from_slice(input) else {
        return CommandError::ClaudeBroken.into();
    };
    let change = match report.get("hook_event_name").and_then(Value::as_str) {
        Some("SubagentStart") => {
            subagent(&report).map(|(session, agent)| Change::Start(session, agent))
        }
        Some("SubagentStop" | "TeammateIdle") => {
            subagent(&report).map(|(session, agent)| Change::Stop(session, agent))
        }
        Some("SessionEnd") => session(&report).map(Change::End),
        Some("SessionStart") => {
            let running = sessions();
            running
                .complete
                .then(|| Change::Keep(running.sessions.into_iter().map(|live| live.id).collect()))
        }
        _ => limits(&report).map(Change::Limits),
    };
    let Some(change) = change else {
        return Ok(());
    };
    let unkept = |error| CommandError::ClaudeUnkept {
        path: path.to_owned(),
        error,
    };
    let mut store = ClaudeStore::open(path).map_err(unkept)?;
    let kept = match change {
        Change::Start(session, agent) => store.start(&session, &agent),
        Change::Stop(session, agent) => store.stop(&session, &agent),
        Change::End(session) => store.end(&session),
        Change::Keep(sessions) => {
            store.keep(&sessions.iter().map(String::as_str).collect::<Vec<_>>())
        }
        Change::Limits(limits) => store.set_limits(limits),
    };
    kept.map_err(unkept)
}

fn session(report: &Map<String, Value>) -> Option<String> {
    let id = report.get("session_id")?.as_str()?;
    is_uuid(id).then(|| id.to_owned())
}

fn subagent(report: &Map<String, Value>) -> Option<(String, String)> {
    let agent = report.get("agent_id")?.as_str().filter(|id| is_agent(id))?;
    Some((session(report)?, agent.to_owned()))
}

fn is_agent(id: &str) -> bool {
    (1..=LONGEST_AGENT).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn limits(report: &Map<String, Value>) -> Option<ClaudeLimits> {
    let Some(Value::Object(limits)) = report.get("rate_limits") else {
        return None;
    };
    Some(ClaudeLimits {
        five_hour: limits.get("five_hour").and_then(window),
        seven_day: limits.get("seven_day").and_then(window),
    })
}

fn window(window: &Value) -> Option<ClaudeWindow> {
    let used = window
        .get("used_percentage")?
        .as_f64()
        .filter(|used| *used >= 0.0)?;
    let resets_at = window.get("resets_at")?.as_u64()?;
    Some(ClaudeWindow { used, resets_at })
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use rappel_store::ClaudeReading;

    use super::*;
    use crate::claude::running::{
        Live,
        tests::{ONE, TWO},
    };

    struct Scratch {
        dir: PathBuf,
    }

    impl Scratch {
        fn new(case: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!(
                "rappel-claude-report-{}-{case}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            Scratch { dir }
        }

        fn store(&self) -> PathBuf {
            self.dir.join(FILES).join(STORE)
        }

        fn keep(&self, input: &[u8]) -> Result<(), CommandError<'static>> {
            keep(&self.store(), input, || panic!("no session starts"))
        }

        fn read(&self) -> ClaudeReading {
            ClaudeStore::open(&self.store()).unwrap().read().unwrap()
        }

        fn counts(&self) -> Vec<(String, usize)> {
            self.read().subagents.into_iter().collect()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn hook(event: &str, session: &str, agent: &str) -> Vec<u8> {
        format!(
            r#"{{"session_id":"{session}","transcript_path":"/home/me/.claude/projects/p/{session}.jsonl","cwd":"/home/me","hook_event_name":"{event}","agent_id":"{agent}","agent_type":"Explore"}}"#
        )
        .into_bytes()
    }

    fn session_hook(event: &str, session: &str) -> Vec<u8> {
        format!(r#"{{"session_id":"{session}","hook_event_name":"{event}","source":"startup","reason":"clear"}}"#)
            .into_bytes()
    }

    // Exercises the place of the store.
    // Simulates a session with XDG_RUNTIME_DIR, without it, and with a
    // relative one, which names no place of its own.
    #[test]
    fn keeps_the_store_under_the_runtime_directory() {
        assert_eq!(
            store_path(Some(OsString::from("/run/user/1000"))),
            Some(PathBuf::from("/run/user/1000/rappel/claude.db"))
        );
        assert_eq!(store_path(None), None);
        assert_eq!(store_path(Some(OsString::from("run"))), None);
    }

    // Exercises the subagents that the hooks report.
    // Simulates the hooks of a session that starts two subagents, stops
    // one twice, resumes it, and has a teammate go idle, and a stop whose
    // start ran before the hooks were installed.
    #[test]
    fn keeps_each_running_subagent() {
        let scratch = Scratch::new("subagents");
        // Each start adds its subagent, in a store that only the user can
        // read.
        scratch
            .keep(&hook("SubagentStart", ONE, "a6fdaf16d823fb42c"))
            .unwrap();
        scratch
            .keep(&hook("SubagentStart", ONE, "agent-abc_123"))
            .unwrap();
        assert_eq!(scratch.counts(), [(ONE.to_owned(), 2)]);
        let mode = fs::metadata(scratch.store()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // A stop removes the subagent, and a second stop changes nothing.
        for _ in 0..2 {
            scratch
                .keep(&hook("SubagentStop", ONE, "a6fdaf16d823fb42c"))
                .unwrap();
        }
        assert_eq!(scratch.counts(), [(ONE.to_owned(), 1)]);
        // A resumed subagent starts again.
        scratch
            .keep(&hook("SubagentStart", ONE, "a6fdaf16d823fb42c"))
            .unwrap();
        assert_eq!(scratch.counts(), [(ONE.to_owned(), 2)]);
        // A teammate that goes idle counts as stopped.
        scratch
            .keep(&hook("TeammateIdle", ONE, "agent-abc_123"))
            .unwrap();
        assert_eq!(scratch.counts(), [(ONE.to_owned(), 1)]);
        // A stop without its start changes nothing.
        scratch.keep(&hook("SubagentStop", ONE, "b1")).unwrap();
        assert_eq!(scratch.counts(), [(ONE.to_owned(), 1)]);
    }

    // Exercises the end and the start of sessions.
    // Simulates a session that ends, as after /clear, while another runs,
    // a session killed with a subagent, so that neither its stop nor its
    // end ran, and a start while a sessions file cannot be read.
    #[test]
    fn removes_the_subagents_of_sessions_that_ended() {
        let scratch = Scratch::new("sessions");
        for (session, agent) in [(ONE, "a1"), (ONE, "a2"), (TWO, "b1")] {
            scratch
                .keep(&hook("SubagentStart", session, agent))
                .unwrap();
        }
        // The end of a session removes its subagents.
        scratch.keep(&session_hook("SessionEnd", ONE)).unwrap();
        assert_eq!(scratch.counts(), [(TWO.to_owned(), 1)]);
        // A start while a sessions file cannot be read removes nothing,
        // since the file may name the session of the subagent.
        let start = session_hook("SessionStart", ONE);
        let partial = || Running {
            sessions: Vec::new(),
            complete: false,
        };
        keep(&scratch.store(), &start, partial).unwrap();
        assert_eq!(scratch.counts(), [(TWO.to_owned(), 1)]);
        // A start removes the subagents of the sessions that no longer
        // run, and keeps those of the sessions that do.
        let running = |ids: &[&str]| {
            let sessions = ids
                .iter()
                .map(|id| Live {
                    id: (*id).to_owned(),
                    busy: false,
                    spare: false,
                    name: String::new(),
                })
                .collect();
            move || Running {
                sessions,
                complete: true,
            }
        };
        keep(&scratch.store(), &start, running(&[ONE, TWO])).unwrap();
        assert_eq!(scratch.counts(), [(TWO.to_owned(), 1)]);
        keep(&scratch.store(), &start, running(&[ONE])).unwrap();
        assert_eq!(scratch.counts(), []);
    }

    // Exercises the ids that the hooks give.
    // Simulates hooks whose session is not a UUID, whose agent id is
    // empty, too long, or holds other characters, a hook without an
    // agent id, the end of a session that is not a UUID, and an event
    // that rappel does not follow.
    #[test]
    fn ignores_the_reports_it_cannot_name() {
        let scratch = Scratch::new("names");
        let long = "a".repeat(65);
        let ignored = [
            hook("SubagentStart", "not-a-session", "a1"),
            hook("SubagentStart", ONE, ""),
            hook("SubagentStart", ONE, &long),
            hook("SubagentStart", ONE, ".."),
            hook("SubagentStart", ONE, "a/b"),
            format!(r#"{{"session_id":"{ONE}","hook_event_name":"SubagentStart"}}"#).into_bytes(),
            session_hook("SessionEnd", "x"),
            hook("PreToolUse", ONE, "a1"),
        ];
        for report in ignored {
            scratch.keep(&report).unwrap();
        }
        // None of them makes the store.
        assert!(!scratch.store().exists());
        // The longest id still counts.
        let longest = "a".repeat(64);
        scratch.keep(&hook("SubagentStart", ONE, &longest)).unwrap();
        assert_eq!(scratch.counts(), [(ONE.to_owned(), 1)]);
    }

    // Exercises the limits of the status line.
    // Simulates the status line of a subscriber with both windows, then
    // with one, then before the first reply of a session, which has no
    // rate_limits, and with windows that are not numbers, are below 0,
    // reset at a time that is not a whole second, or come behind a
    // gateway with a spend limit, and a status line that names an event.
    #[test]
    fn keeps_the_last_limits_of_the_status_line() {
        let scratch = Scratch::new("limits");
        let status = |limits: &str| {
            format!(r#"{{"session_id":"{ONE}","model":{{"id":"m"}},"rate_limits":{limits}}}"#)
                .into_bytes()
        };
        let window = |used, resets_at| Some(ClaudeWindow { used, resets_at });
        // Both windows are kept.
        let both = status(
            r#"{"five_hour":{"used_percentage":42,"resets_at":1738425600},"seven_day":{"used_percentage":63.5,"resets_at":1738857600,"other":1}}"#,
        );
        scratch.keep(&both).unwrap();
        assert_eq!(
            scratch.read().limits,
            ClaudeLimits {
                five_hour: window(42.0, 1_738_425_600),
                seven_day: window(63.5, 1_738_857_600),
            }
        );
        // A report with one window drops the other.
        let one = status(r#"{"seven_day":{"used_percentage":64,"resets_at":1738857600}}"#);
        scratch.keep(&one).unwrap();
        let weekly = ClaudeLimits {
            five_hour: None,
            seven_day: window(64.0, 1_738_857_600),
        };
        assert_eq!(scratch.read().limits, weekly);
        // A report without rate_limits keeps the limits.
        let before = format!(r#"{{"session_id":"{ONE}","model":{{"id":"m"}}}}"#);
        scratch.keep(before.as_bytes()).unwrap();
        assert_eq!(scratch.read().limits, weekly);
        // Windows that cannot be read are left out, as are the other
        // limits.
        let wrong = status(
            r#"{"five_hour":{"used_percentage":"42","resets_at":1},"seven_day":{"used_percentage":-1,"resets_at":1},"spend_limit":{"used_percentage":5,"resets_at":1}}"#,
        );
        scratch.keep(&wrong).unwrap();
        assert_eq!(scratch.read().limits, ClaudeLimits::default());
        scratch
            .keep(&status(
                r#"{"five_hour":{"used_percentage":1,"resets_at":1.5}}"#,
            ))
            .unwrap();
        assert_eq!(scratch.read().limits, ClaudeLimits::default());
        // A status line that names an event other than the five hooks of
        // rappel still gives its limits.
        let named = format!(
            r#"{{"session_id":"{ONE}","hook_event_name":"Status","rate_limits":{{"seven_day":{{"used_percentage":64,"resets_at":1738857600}}}}}}"#
        );
        scratch.keep(named.as_bytes()).unwrap();
        assert_eq!(scratch.read().limits, weekly);
    }

    // Exercises a report that is not one.
    // Simulates rappel claude report run by hand, with text, a JSON array,
    // or nothing on stdin.
    #[test]
    fn rejects_a_report_that_is_not_an_object() {
        let scratch = Scratch::new("broken");
        for input in [&b"hello"[..], b"[1]", b""] {
            let error = scratch.keep(input).unwrap_err();
            assert!(matches!(error, CommandError::ClaudeBroken), "{error}");
        }
        assert!(!scratch.dir.exists());
    }

    // Exercises a store that cannot be made.
    // Simulates a runtime directory whose rappel directory is a file.
    #[test]
    fn fails_when_it_cannot_keep_a_report() {
        let scratch = Scratch::new("unkept");
        fs::create_dir_all(&scratch.dir).unwrap();
        fs::write(scratch.dir.join(FILES), b"").unwrap();
        for report in [
            hook("SubagentStart", ONE, "a1"),
            br#"{"rate_limits":{}}"#.to_vec(),
        ] {
            let error = scratch.keep(&report).unwrap_err();
            assert!(matches!(
                &error,
                CommandError::ClaudeUnkept { path, .. } if *path == scratch.store()
            ));
        }
    }
}
