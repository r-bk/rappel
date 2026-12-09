use std::{ffi::OsStr, fs, io::ErrorKind, path::Path};

use serde_json::Value;

use crate::claude::{is_uuid, proc_start, read_small, start_time};

pub(super) const PROC: &str = "/proc";
const SESSION_FILE: &str = ".json";
const BUSY: &str = "busy";
const SPARE: &str = "spare";
const NAME: &str = "name";
const CWD: &str = "cwd";
const SHORT_ID: usize = 8;
const NAME_LIMIT: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Running {
    pub(super) sessions: Vec<Live>,
    pub(super) complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Live {
    pub(super) id: String,
    pub(super) busy: bool,
    pub(super) spare: bool,
    pub(super) name: String,
}

enum Found {
    Live(Live),
    Gone,
    Unknown,
}

pub(super) fn running(proc: &Path, dir: Option<&Path>) -> Running {
    let mut running = Running::default();
    let Some(dir) = dir else {
        return running;
    };
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            running.complete = error.kind() == ErrorKind::NotFound;
            return running;
        }
    };
    running.complete = true;
    for entry in entries {
        let Ok(entry) = entry else {
            running.complete = false;
            continue;
        };
        let name = entry.file_name();
        let pid = name
            .to_str()
            .and_then(|name| name.strip_suffix(SESSION_FILE))
            .and_then(|pid| pid.parse().ok());
        let Some(pid) = pid else {
            continue;
        };
        match session(proc, &entry.path(), pid) {
            Found::Live(live) => running.sessions.push(live),
            Found::Gone => {}
            Found::Unknown => running.complete = false,
        }
    }
    running
}

fn session(proc: &Path, path: &Path, pid: u32) -> Found {
    let Some(bytes) = read_small(path) else {
        return match fs::symlink_metadata(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Found::Gone,
            _ => Found::Unknown,
        };
    };
    let Ok(file) = serde_json::from_slice::<Value>(&bytes) else {
        return Found::Unknown;
    };
    let id = file.get("sessionId").and_then(Value::as_str);
    let started = proc_start(&file);
    let ours = file.get("pid").and_then(Value::as_u64) == Some(u64::from(pid));
    let (Some(id), Some(started), true) = (id.filter(|id| is_uuid(id)), started, ours) else {
        return Found::Gone;
    };
    let stat = fs::read(proc.join(pid.to_string()).join("stat"));
    if stat.ok().and_then(|stat| start_time(&stat)) != Some(started) {
        return Found::Gone;
    }
    Found::Live(Live {
        id: id.to_owned(),
        busy: file.get("status").and_then(Value::as_str) == Some(BUSY),
        spare: file.get(SPARE).and_then(Value::as_bool) == Some(true),
        name: name_of(&file, id),
    })
}

fn name_of(file: &Value, id: &str) -> String {
    let text = |key: &str| {
        let text = file.get(key).and_then(Value::as_str);
        text.filter(|text| {
            text.chars()
                .any(|ch| !ch.is_control() && !ch.is_whitespace())
        })
    };
    let folder = text(CWD)
        .and_then(|cwd| Path::new(cwd).file_name())
        .and_then(OsStr::to_str);
    let name = text(NAME).or(folder).unwrap_or(&id[..SHORT_ID]);
    name.chars()
        .filter(|ch| !ch.is_control())
        .take(NAME_LIMIT)
        .collect()
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::PathBuf;

    use super::*;

    pub(in crate::claude) const ONE: &str = "0b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
    pub(in crate::claude) const TWO: &str = "1b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
    const ENDED: &str = "2b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
    pub(in crate::claude) const SPARE_ID: &str = "3b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";

    pub(in crate::claude) struct Sessions {
        pub(in crate::claude) root: PathBuf,
    }

    impl Sessions {
        pub(in crate::claude) fn new(case: &str) -> Sessions {
            let root = std::env::temp_dir().join(format!(
                "rappel-claude-running-{}-{case}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            for dir in ["proc", "sessions"] {
                fs::create_dir_all(root.join(dir)).unwrap();
            }
            Sessions { root }
        }

        pub(in crate::claude) fn proc(&self) -> PathBuf {
            self.root.join("proc")
        }

        pub(in crate::claude) fn dir(&self) -> PathBuf {
            self.root.join("sessions")
        }

        pub(in crate::claude) fn process(&self, pid: u32, start: u64) {
            let dir = self.proc().join(pid.to_string());
            fs::create_dir_all(&dir).unwrap();
            let stat = format!(
                "{pid} (claude) S 1 {pid} {pid} 34816 {pid} 4194560 100 0 0 0 1 2 0 0 20 0 9 0 {start} 1000 10"
            );
            fs::write(dir.join("stat"), stat).unwrap();
        }

        pub(in crate::claude) fn session(&self, pid: u32, start: u64, id: &str, status: &str) {
            let file = format!(
                r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/home/me","procStart":"{start}","version":"2.1.339","kind":"interactive","status":"{status}"}}"#
            );
            self.write(&format!("{pid}.json"), &file);
        }

        pub(in crate::claude) fn spare(&self, pid: u32, start: u64, id: &str) {
            let file = format!(
                r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/home/me","procStart":"{start}","version":"2.1.340","kind":"bg","status":"idle","spare":true,"unwatched":true}}"#
            );
            self.write(&format!("{pid}.json"), &file);
        }

        pub(in crate::claude) fn write(&self, name: &str, text: &str) {
            fs::write(self.dir().join(name), text).unwrap();
        }

        fn running(&self) -> Running {
            running(&self.proc(), Some(&self.dir()))
        }
    }

    impl Drop for Sessions {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn ids(running: &Running) -> Vec<(&str, bool)> {
        let mut ids: Vec<_> = running
            .sessions
            .iter()
            .map(|live| (live.id.as_str(), live.busy))
            .collect();
        ids.sort_unstable();
        ids
    }

    // Exercises the name that a session shows under in its list.
    // Simulates a file with a name, one with a blank name, one whose
    // folder is the root, one whose name is not text, a name with an
    // escape sequence, and a long name.
    #[test]
    fn names_a_session_by_its_name_or_its_folder() {
        let name = |json: &str| name_of(&serde_json::from_str(json).unwrap(), ONE);
        // The name wins over the folder.
        assert_eq!(
            name(r#"{"name":"rappel-dc","cwd":"/home/me/rappel"}"#),
            "rappel-dc"
        );
        // A blank name gives way to the last part of the folder.
        assert_eq!(name(r#"{"name":" ","cwd":"/home/me/rappel"}"#), "rappel");
        // Without either, the session shows the start of its id.
        assert_eq!(name(r#"{"cwd":"/"}"#), "0b6f3c1e");
        assert_eq!(name(r#"{"name":7}"#), "0b6f3c1e");
        // Control characters do not reach the list.
        assert_eq!(name(r#"{"name":"a\u001b[31mb"}"#), "a[31mb");
        // A long name keeps its first 64 characters.
        let long = format!(r#"{{"name":"{}"}}"#, "x".repeat(100));
        assert_eq!(name(&long), "x".repeat(64));
    }

    // Exercises the sessions that run.
    // Simulates two running sessions, one busy and one idle, the file of
    // a session whose process ended, one of a process that reused the
    // pid, one that names another pid, one whose id is not a UUID, a
    // spare session that the daemon of agent view keeps ready, and the
    // key files that Claude Code keeps next to the sessions files.
    #[test]
    fn finds_the_running_sessions() {
        let sessions = Sessions::new("count");
        // Two sessions run, one of them busy.
        sessions.process(100, 7518);
        sessions.session(100, 7518, ONE, "busy");
        sessions.process(200, 9000);
        sessions.session(200, 9000, TWO, "idle");
        // A session whose process ended, one whose pid another process
        // took, one that names another pid and one with an id that is not
        // a UUID do not count.
        sessions.session(300, 1, ENDED, "busy");
        sessions.process(400, 2);
        sessions.session(400, 1, ENDED, "busy");
        sessions.write(
            "500.json",
            &format!(r#"{{"pid":100,"sessionId":"{ONE}","procStart":"7518","status":"busy"}}"#),
        );
        sessions.process(600, 3);
        sessions.write(
            "600.json",
            r#"{"pid":600,"sessionId":"x","procStart":"3","status":"busy"}"#,
        );
        // A spare session runs, and says that it is one.
        sessions.process(700, 4);
        sessions.spare(700, 4, SPARE_ID);
        sessions.write("100.0123abcd.key", "secret");
        let running = sessions.running();
        assert_eq!(
            ids(&running),
            [(ONE, true), (TWO, false), (SPARE_ID, false)]
        );
        let spares = running.sessions.iter().filter(|live| live.spare);
        let spares: Vec<_> = spares.map(|live| live.id.as_str()).collect();
        assert_eq!(spares, [SPARE_ID]);
        assert!(running.complete);
    }

    // Exercises what is known of the sessions.
    // Simulates a sessions file read while Claude Code writes it, no
    // sessions directory, and no place for it, as without HOME.
    #[test]
    fn tells_whether_it_knows_every_session() {
        let sessions = Sessions::new("complete");
        sessions.process(100, 7518);
        sessions.session(100, 7518, ONE, "idle");
        // A file cut short may name a session, so what is found is not
        // all.
        sessions.write("200.json", r#"{"pid":200,"sessi"#);
        let running = sessions.running();
        assert_eq!(ids(&running), [(ONE, false)]);
        assert!(!running.complete);
        // Without a sessions directory no session runs.
        fs::remove_dir_all(sessions.dir()).unwrap();
        assert_eq!(
            sessions.running(),
            Running {
                sessions: Vec::new(),
                complete: true
            }
        );
        // Without a place for it nothing is known.
        assert_eq!(super::running(&sessions.proc(), None), Running::default());
    }
}
