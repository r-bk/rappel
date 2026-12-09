use std::{
    env,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rappel_store::{ClaudeReading, ClaudeStore, ClaudeWindow};

use crate::claude::{
    CONFIG_VARIABLE, SESSIONS, config_dir,
    report::{RUNTIME_VARIABLE, store_path},
    running::{PROC, running},
};

const RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activity {
    pub sessions: usize,
    pub busy: usize,
    pub subagents: usize,
    pub five_hour: Option<Limit>,
    pub seven_day: Option<Limit>,
    pub live: Vec<LiveSession>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveSession {
    pub name: String,
    pub busy: bool,
    pub subagents: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub used: f64,
    pub resets_at: u64,
}

pub struct Watch {
    proc: PathBuf,
    sessions: Option<PathBuf>,
    store: Option<PathBuf>,
    last: ClaudeReading,
    failed: Option<SystemTime>,
}

impl Watch {
    pub fn new() -> Watch {
        let config = config_dir(env::var_os(CONFIG_VARIABLE), env::var_os("HOME"));
        Watch::at(
            PathBuf::from(PROC),
            config.map(|dir| dir.join(SESSIONS)),
            store_path(env::var_os(RUNTIME_VARIABLE)),
        )
    }

    pub fn at(proc: PathBuf, sessions: Option<PathBuf>, store: Option<PathBuf>) -> Watch {
        Watch {
            proc,
            sessions,
            store,
            last: ClaudeReading::default(),
            failed: None,
        }
    }

    pub fn read(&mut self, now: SystemTime) -> Activity {
        let running = running(&self.proc, self.sessions.as_deref());
        let live: Vec<&str> = running
            .sessions
            .iter()
            .map(|live| live.id.as_str())
            .collect();
        self.last = self.reading(running.complete.then_some(&live), now);
        let now = now
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let limit = |window: Option<ClaudeWindow>| {
            window
                .filter(|window| window.resets_at > now)
                .map(|window| Limit {
                    used: window.used,
                    resets_at: window.resets_at,
                })
        };
        let sessions = running.sessions.iter().filter(|live| !live.spare);
        let subagents = |id: &str| self.last.subagents.get(id).copied().unwrap_or(0);
        let shown = sessions.clone().map(|live| LiveSession {
            name: live.name.clone(),
            busy: live.busy,
            subagents: subagents(&live.id),
        });
        Activity {
            sessions: sessions.clone().count(),
            busy: sessions.filter(|live| live.busy).count(),
            subagents: live
                .iter()
                .filter_map(|id| self.last.subagents.get(*id))
                .sum(),
            five_hour: limit(self.last.limits.five_hour),
            seven_day: limit(self.last.limits.seven_day),
            live: shown.collect(),
        }
    }

    fn reading(&mut self, live: Option<&Vec<&str>>, now: SystemTime) -> ClaudeReading {
        let Some(path) = self.store.as_deref().filter(|path| path.exists()) else {
            return ClaudeReading::default();
        };
        let waiting = self
            .failed
            .is_some_and(|at| now.duration_since(at).is_ok_and(|waited| waited < RETRY));
        if waiting {
            return self.last.clone();
        }
        let (reading, kept) = match ClaudeStore::open(path) {
            Ok(mut store) => {
                let kept = live.is_none_or(|live| store.keep(live).is_ok());
                (store.read().ok(), kept)
            }
            Err(_) => (None, false),
        };
        self.failed = (reading.is_none() || !kept).then_some(now);
        reading.unwrap_or_else(|| self.last.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, Permissions},
        os::unix::fs::PermissionsExt,
        time::Duration,
    };

    use rappel_store::ClaudeLimits;

    use super::*;
    use crate::claude::running::tests::{ONE, SPARE_ID, Sessions, TWO};

    const ENDED: &str = "2b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
    const NOW: u64 = 1_765_000_000;

    struct Layout {
        sessions: Sessions,
    }

    impl Layout {
        fn new(case: &str) -> Layout {
            Layout {
                sessions: Sessions::new(&format!("activity-{case}")),
            }
        }

        fn path(&self) -> PathBuf {
            self.sessions.root.join("claude.db")
        }

        fn store(&self) -> ClaudeStore {
            ClaudeStore::open(&self.path()).unwrap()
        }

        fn watch(&self) -> Watch {
            Watch::at(
                self.sessions.proc(),
                Some(self.sessions.dir()),
                Some(self.path()),
            )
        }

        fn subagents(&self) -> Vec<(String, usize)> {
            self.store().read().unwrap().subagents.into_iter().collect()
        }
    }

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    // Exercises the count of the sessions and of their subagents.
    // Simulates two running sessions, one busy with two subagents and one
    // idle with one, and a spare session that the daemon of agent view
    // keeps ready.
    #[test]
    fn counts_the_running_sessions_and_their_subagents() {
        let layout = Layout::new("count");
        layout.sessions.process(100, 7518);
        layout.sessions.session(100, 7518, ONE, "busy");
        layout.sessions.process(200, 9000);
        layout.sessions.session(200, 9000, TWO, "idle");
        layout.sessions.process(300, 4);
        layout.sessions.spare(300, 4, SPARE_ID);
        let mut store = layout.store();
        for (session, agent) in [(ONE, "a1"), (ONE, "a2"), (TWO, "b1")] {
            store.start(session, agent).unwrap();
        }
        // The spare is not one of the sessions of the user.
        let activity = layout.watch().read(at(NOW));
        assert_eq!(
            (activity.sessions, activity.busy, activity.subagents),
            (2, 1, 3)
        );
        // The sessions come one by one for the list, named by the folder
        // they run in, with their subagents.
        let mut live = activity.live;
        live.sort_by_key(|live| live.subagents);
        let session = |busy, subagents| LiveSession {
            name: "me".to_owned(),
            busy,
            subagents,
        };
        assert_eq!(live, [session(false, 1), session(true, 2)]);
    }

    // Exercises the removal of the subagents of sessions that ended.
    // Simulates a session killed while it had a subagent, so that neither
    // its SubagentStop nor its SessionEnd ran, and a sessions file read
    // while Claude Code writes it.
    #[test]
    fn removes_the_subagents_of_sessions_that_ended() {
        let layout = Layout::new("prune");
        layout.sessions.process(100, 7518);
        layout.sessions.session(100, 7518, ONE, "idle");
        let mut store = layout.store();
        store.start(ONE, "a1").unwrap();
        store.start(ENDED, "z1").unwrap();
        let mut watch = layout.watch();
        // A sessions file cut short removes nothing, since it may name
        // the session of the subagent, which does not count either.
        layout.sessions.write("200.json", r#"{"pid":200,"sessi"#);
        let activity = watch.read(at(NOW));
        assert_eq!((activity.sessions, activity.subagents), (1, 1));
        assert_eq!(
            layout.subagents(),
            [(ONE.to_owned(), 1), (ENDED.to_owned(), 1)]
        );
        // Once every file reads, the subagents of the session that ended
        // go, and the others stay.
        fs::remove_file(layout.sessions.dir().join("200.json")).unwrap();
        let activity = watch.read(at(NOW));
        assert_eq!((activity.sessions, activity.subagents), (1, 1));
        assert_eq!(layout.subagents(), [(ONE.to_owned(), 1)]);
    }

    // Exercises the limits that the status line reported.
    // Simulates both windows, a window whose reset passed, and no store,
    // as before the first report or after rappel claude uninstall.
    #[test]
    fn reads_the_limits_that_have_not_reset() {
        let layout = Layout::new("limits");
        let mut watch = layout.watch();
        // Without a store nothing shows, and none is made.
        assert_eq!(watch.read(at(NOW)), Activity::default());
        assert!(!layout.path().exists());
        // Both windows show until they reset.
        let window = |used, resets_at| Some(ClaudeWindow { used, resets_at });
        layout
            .store()
            .set_limits(ClaudeLimits {
                five_hour: window(42.0, NOW + 60),
                seven_day: window(63.5, NOW + 600),
            })
            .unwrap();
        let activity = watch.read(at(NOW));
        let limit = |used, resets_at| Some(Limit { used, resets_at });
        assert_eq!(
            (activity.five_hour, activity.seven_day),
            (limit(42.0, NOW + 60), limit(63.5, NOW + 600))
        );
        // A window whose reset time came shows nothing.
        let activity = watch.read(at(NOW + 60));
        assert_eq!(activity.five_hour, None);
        assert!(activity.seven_day.is_some());
        // Once the store goes, so do the limits.
        ClaudeStore::remove(&layout.path()).unwrap();
        assert_eq!(watch.read(at(NOW)), Activity::default());
    }

    // Exercises a store that cannot be read for a while.
    // Simulates a store that cannot be opened, as one still locked past
    // the wait of a reading, which opens again before a minute has
    // passed and after it.
    #[test]
    fn keeps_the_last_reading_when_the_store_fails() {
        let layout = Layout::new("failed");
        layout.sessions.process(100, 7518);
        layout.sessions.session(100, 7518, ONE, "busy");
        layout.store().start(ONE, "a1").unwrap();
        let mut watch = layout.watch();
        assert_eq!(watch.read(at(NOW)).subagents, 1);
        // A store that cannot be opened counts what was read last.
        fs::set_permissions(layout.path(), Permissions::from_mode(0o000)).unwrap();
        assert_eq!(watch.read(at(NOW)).subagents, 1);
        // Once it opens again, it is left alone for a minute after the
        // failure, so that a store that keeps failing warns once a
        // minute, and read again after it.
        fs::set_permissions(layout.path(), Permissions::from_mode(0o600)).unwrap();
        layout.store().start(ONE, "a2").unwrap();
        assert_eq!(watch.read(at(NOW + 59)).subagents, 1);
        assert_eq!(watch.read(at(NOW + 60)).subagents, 2);
    }

    // Exercises a rappel without the places of the reports.
    // Simulates a rappel started without XDG_RUNTIME_DIR, and one without
    // HOME, next to a running session that has a subagent.
    #[test]
    fn counts_what_it_can_without_its_places() {
        let layout = Layout::new("unset");
        layout.sessions.process(100, 7518);
        layout.sessions.session(100, 7518, ONE, "busy");
        layout.store().start(ONE, "a1").unwrap();
        // Without the store only the sessions count.
        let mut watch = Watch::at(layout.sessions.proc(), Some(layout.sessions.dir()), None);
        let activity = watch.read(at(NOW));
        assert_eq!((activity.sessions, activity.subagents), (1, 0));
        // Without the sessions nothing counts, and no subagent is removed.
        let mut watch = Watch::at(layout.sessions.proc(), None, Some(layout.path()));
        assert_eq!(watch.read(at(NOW)), Activity::default());
        assert_eq!(layout.subagents(), [(ONE.to_owned(), 1)]);
    }
}
