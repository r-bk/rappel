use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread::{self, JoinHandle},
};

use rappel_store::{SavedTab, Session, Store, TabId};

use crate::tab::Tab;

pub struct Keeper {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    last: Option<Session>,
}

#[derive(Default)]
struct Shared {
    pending: Mutex<Pending>,
    ready: Condvar,
}

#[derive(Default)]
struct Pending {
    session: Option<Session>,
    closing: bool,
}

impl Keeper {
    pub fn start(store: Store, last: Option<Session>) -> Option<Keeper> {
        let shared = Arc::new(Shared::default());
        let kept = shared.clone();
        let spawned = thread::Builder::new()
            .name("store".to_owned())
            .spawn(move || write(store, &kept));
        match spawned {
            Ok(thread) => Some(Keeper {
                shared,
                thread: Some(thread),
                last,
            }),
            Err(error) => {
                tracing::warn!(%error, "cannot start the thread of the store, so rappel keeps no tabs");
                None
            }
        }
    }

    pub fn keep(&mut self, tabs: &[Tab], active: usize) {
        let active = tabs.get(active).map(|tab| tab.id);
        let unchanged = |last: &Session| same(last, tabs.iter().map(parts), active);
        if !self.last.as_ref().is_some_and(unchanged) {
            self.hand_over(tabs, active);
        }
    }

    pub fn keep_now(&mut self, tabs: &[Tab], active: usize) {
        self.hand_over(tabs, tabs.get(active).map(|tab| tab.id));
    }

    fn hand_over(&mut self, tabs: &[Tab], active: Option<TabId>) {
        if tabs.is_empty() {
            return;
        }
        let session = session(tabs, active);
        self.last = Some(session.clone());
        let mut pending = self
            .shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        pending.session = Some(session);
        self.shared.ready.notify_one();
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closing = true;
        self.shared.ready.notify_one();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("the thread of the store panicked");
        }
    }
}

pub fn restore_directory(saved: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    saved.filter(|dir| dir.is_dir()).or(home)
}

fn write(mut store: Store, shared: &Shared) {
    loop {
        let session = {
            let mut pending = shared
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            while pending.session.is_none() && !pending.closing {
                pending = shared
                    .ready
                    .wait(pending)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            match pending.session.take() {
                Some(session) => session,
                None => return,
            }
        };
        if let Err(error) = store.save(&session) {
            tracing::warn!(%error, "the tabs are not kept");
        }
    }
}

fn session(tabs: &[Tab], active: Option<TabId>) -> Session {
    Session {
        tabs: tabs
            .iter()
            .map(|tab| SavedTab {
                id: tab.id,
                name: tab.name.clone(),
                directory: tab.known_directory.clone(),
                claude_session: tab.claude_session.clone(),
                resume: None,
            })
            .collect(),
        active,
    }
}

type Parts<'a> = (TabId, Option<&'a str>, Option<&'a Path>, Option<&'a str>);

fn parts(tab: &Tab) -> Parts<'_> {
    (
        tab.id,
        tab.name.as_deref(),
        tab.known_directory.as_deref(),
        tab.claude_session.as_deref(),
    )
}

fn same<'a>(
    last: &Session,
    tabs: impl ExactSizeIterator<Item = Parts<'a>>,
    active: Option<TabId>,
) -> bool {
    last.tabs.len() == tabs.len()
        && last.active == active
        && last
            .tabs
            .iter()
            .zip(tabs)
            .all(|(saved, (id, name, directory, claude_session))| {
                saved.id == id
                    && saved.name.as_deref() == name
                    && saved.directory.as_deref() == directory
                    && saved.claude_session.as_deref() == claude_session
            })
}

#[cfg(test)]
mod tests {
    use std::{env, fs};

    use super::*;

    const SESSION: &str = "0b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";

    // Exercises the directory that a restored tab starts in.
    // Simulates a kept directory that exists, one that was removed since,
    // and a tab that kept none.
    #[test]
    fn opens_a_tab_whose_directory_is_gone_at_home() {
        let home = Some(PathBuf::from("/home/me"));
        // A directory that exists is where the tab starts.
        let here = env::current_dir().unwrap();
        assert_eq!(
            restore_directory(Some(here.clone()), home.clone()),
            Some(here)
        );
        // A directory that is gone, or none, gives the home directory.
        let gone = env::temp_dir().join(format!("rappel-gone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&gone);
        assert_eq!(restore_directory(Some(gone), home.clone()), home);
        assert_eq!(restore_directory(None, home.clone()), home);
    }

    // Exercises when the main loop hands the session over.
    // Simulates the tabs as they were written, and then with another name,
    // another directory, another Claude Code session, another tab, another
    // order and another active tab.
    #[test]
    fn tells_a_changed_session_from_the_one_written() {
        let (one, two) = (TabId::new(), TabId::new());
        let home = Path::new("/home");
        let last = Session {
            tabs: vec![
                SavedTab {
                    id: one,
                    name: Some("logs".to_owned()),
                    directory: Some(home.to_owned()),
                    claude_session: Some(SESSION.to_owned()),
                    resume: None,
                },
                SavedTab {
                    id: two,
                    name: None,
                    directory: None,
                    claude_session: None,
                    resume: None,
                },
            ],
            active: Some(two),
        }; // The tabs as they were written are the same session.
        let written = [
            (one, Some("logs"), Some(home), Some(SESSION)),
            (two, None, None, None),
        ];
        assert!(same(&last, written.iter().copied(), Some(two)));
        // Each change makes another one.
        let renamed = [(one, Some("build"), Some(home), Some(SESSION)), written[1]];
        assert!(!same(&last, renamed.iter().copied(), Some(two)));
        let moved = [
            (one, Some("logs"), Some(Path::new("/tmp")), Some(SESSION)),
            written[1],
        ];
        assert!(!same(&last, moved.iter().copied(), Some(two)));
        let ended = [(one, Some("logs"), Some(home), None), written[1]];
        assert!(!same(&last, ended.iter().copied(), Some(two)));
        let opened = [written[0], written[1], (TabId::new(), None, None, None)];
        assert!(!same(&last, opened.iter().copied(), Some(two)));
        let reordered = [written[1], written[0]];
        assert!(!same(&last, reordered.iter().copied(), Some(two)));
        assert!(!same(&last, written.iter().copied(), Some(one)));
    }

    // Exercises the thread that writes the sessions.
    // Simulates sessions handed over faster than they are written, and the
    // end of rappel right after the last one.
    #[test]
    fn writes_the_last_session_before_rappel_ends() {
        let dir = env::temp_dir().join(format!("rappel-keeper-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("rappel.db");
        // Start the thread on a new store, as Keeper::start does.
        let shared = Arc::new(Shared::default());
        let kept = shared.clone();
        let store = Store::open(&path).unwrap();
        let thread = thread::spawn(move || write(store, &kept));
        let keeper = Keeper {
            shared,
            thread: Some(thread),
            last: None,
        };
        // Hand over three sessions in a row, the last with two tabs.
        let tab = |name: &str| SavedTab {
            id: TabId::new(),
            name: Some(name.to_owned()),
            directory: None,
            claude_session: None,
            resume: None,
        };
        let last = Session {
            tabs: vec![tab("a"), tab("b")],
            active: None,
        };
        for session in [
            Session::default(),
            Session {
                tabs: vec![tab("x")],
                active: None,
            },
            last.clone(),
        ] {
            let mut pending = keeper.shared.pending.lock().unwrap();
            pending.session = Some(session);
            keeper.shared.ready.notify_one();
        }
        // Dropping the keeper waits for the last session to be written.
        drop(keeper);
        assert_eq!(Store::open(&path).unwrap().session().unwrap(), last);
        let _ = fs::remove_dir_all(dir);
    }
}
