use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread::{self, JoinHandle},
};

use rappel_store::{
    Resume, SavedDirection, SavedLayout, SavedPane, SavedTab, Session, Store, TabId,
};

use crate::{
    layout::{Direction, Layout},
    pane::Pane,
    resume::Record,
    tab::Tab,
};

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
                panes: tab.panes.iter().map(saved_pane).collect(),
                layout: saved_layout(&tab.layout),
                focused: tab.focused,
            })
            .collect(),
        active,
    }
}

fn saved_pane(pane: &Pane) -> SavedPane {
    SavedPane {
        directory: pane.known_directory.clone(),
        claude_session: pane.claude_session.clone(),
        resume: kept_resume(pane).map(|(record, user)| Resume {
            command: record.command.clone(),
            directory: record.directory.clone(),
            reported: record.reported,
            user,
        }),
    }
}

fn saved_layout(layout: &Layout) -> SavedLayout {
    match layout {
        Layout::Pane(at) => SavedLayout::Pane(*at),
        Layout::Split {
            direction,
            share,
            first,
            second,
        } => SavedLayout::Split {
            direction: saved_direction(*direction),
            share: *share,
            first: Box::new(saved_layout(first)),
            second: Box::new(saved_layout(second)),
        },
    }
}

fn saved_direction(direction: Direction) -> SavedDirection {
    match direction {
        Direction::Right => SavedDirection::Right,
        Direction::Down => SavedDirection::Down,
    }
}

pub fn layout(saved: &SavedLayout) -> Layout {
    match saved {
        SavedLayout::Pane(at) => Layout::Pane(*at),
        SavedLayout::Split {
            direction,
            share,
            first,
            second,
        } => Layout::Split {
            direction: match direction {
                SavedDirection::Right => Direction::Right,
                SavedDirection::Down => Direction::Down,
            },
            share: *share,
            first: Box::new(layout(first)),
            second: Box::new(layout(second)),
        },
    }
}

type Parts<'a> = (TabId, Option<&'a str>, &'a Layout, usize);

type PaneParts<'a> = (Option<&'a Path>, Option<&'a str>, Option<(&'a Record, u32)>);

fn parts(tab: &Tab) -> (Parts<'_>, impl ExactSizeIterator<Item = PaneParts<'_>>) {
    (
        (tab.id, tab.name.as_deref(), &tab.layout, tab.focused),
        tab.panes.iter().map(pane_parts),
    )
}

fn pane_parts(pane: &Pane) -> PaneParts<'_> {
    (
        pane.known_directory.as_deref(),
        pane.claude_session.as_deref(),
        kept_resume(pane),
    )
}

fn kept_resume(pane: &Pane) -> Option<(&Record, u32)> {
    let records = pane.records.as_ref()?;
    Some((records.record()?, records.user()))
}

fn same_resume(saved: Option<&Resume>, kept: Option<(&Record, u32)>) -> bool {
    match (saved, kept) {
        (None, None) => true,
        (Some(saved), Some((record, user))) => {
            saved.command == record.command
                && saved.directory == record.directory
                && saved.reported == record.reported
                && saved.user == user
        }
        _ => false,
    }
}

fn same_layout(saved: &SavedLayout, layout: &Layout) -> bool {
    match (saved, layout) {
        (SavedLayout::Pane(saved), Layout::Pane(at)) => saved == at,
        (
            SavedLayout::Split {
                direction: saved_way,
                share: saved_share,
                first: saved_first,
                second: saved_second,
            },
            Layout::Split {
                direction,
                share,
                first,
                second,
            },
        ) => {
            *saved_way == saved_direction(*direction)
                && saved_share == share
                && same_layout(saved_first, first)
                && same_layout(saved_second, second)
        }
        _ => false,
    }
}

fn same_pane(saved: &SavedPane, (directory, claude_session, resume): PaneParts<'_>) -> bool {
    saved.directory.as_deref() == directory
        && saved.claude_session.as_deref() == claude_session
        && same_resume(saved.resume.as_ref(), resume)
}

fn same<'a, P>(
    last: &Session,
    tabs: impl ExactSizeIterator<Item = (Parts<'a>, P)>,
    active: Option<TabId>,
) -> bool
where
    P: ExactSizeIterator<Item = PaneParts<'a>>,
{
    last.tabs.len() == tabs.len()
        && last.active == active
        && last
            .tabs
            .iter()
            .zip(tabs)
            .all(|(saved, ((id, name, layout, focused), panes))| {
                saved.id == id
                    && saved.name.as_deref() == name
                    && saved.focused == focused
                    && same_layout(&saved.layout, layout)
                    && saved.panes.len() == panes.len()
                    && saved
                        .panes
                        .iter()
                        .zip(panes)
                        .all(|(saved, pane)| same_pane(saved, pane))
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

    // Exercises the splits that the store keeps.
    // Simulates a tab split to the right, with its right side split down
    // at a dragged share, kept and read back.
    #[test]
    fn keeps_the_splits_of_a_tab_as_they_are() {
        let split = |direction, share, first, second| Layout::Split {
            direction,
            share,
            first: Box::new(first),
            second: Box::new(second),
        };
        let right = split(Direction::Down, 0.3, Layout::Pane(2), Layout::Pane(1));
        let layout = split(Direction::Right, 0.5, Layout::Pane(0), right);
        let saved = saved_layout(&layout);
        assert!(same_layout(&saved, &layout));
        assert_eq!(self::layout(&saved), layout);
    }

    type Written<'a> = Vec<(Parts<'a>, Vec<PaneParts<'a>>)>;

    fn check(last: &Session, tabs: &Written<'_>, active: Option<TabId>) -> bool {
        let tabs = tabs
            .iter()
            .map(|(tab, panes)| (*tab, panes.iter().copied()));
        same(last, tabs, active)
    }

    // Exercises when the main loop hands the session over.
    // Simulates the tabs as they were written, one of them split in two,
    // and then with another name, another directory, another Claude Code
    // session, another resume command, another pane, other splits, another
    // focused pane, another tab, another order and another active tab.
    #[test]
    fn tells_a_changed_session_from_the_one_written() {
        let (one, two) = (TabId::new(), TabId::new());
        let (home, tmp) = (Path::new("/home"), Path::new("/tmp"));
        let split = |direction, share| Layout::Split {
            direction,
            share,
            first: Box::new(Layout::Pane(0)),
            second: Box::new(Layout::Pane(1)),
        };
        let lone = Layout::Pane(0);
        let halves = split(Direction::Right, 0.5);
        let quarter = split(Direction::Right, 0.25);
        let down = split(Direction::Down, 0.5);
        let last = Session {
            tabs: vec![
                SavedTab {
                    id: one,
                    name: Some("logs".to_owned()),
                    panes: vec![SavedPane {
                        directory: Some(home.to_owned()),
                        claude_session: Some(SESSION.to_owned()),
                        resume: None,
                    }],
                    layout: SavedLayout::Pane(0),
                    focused: 0,
                },
                SavedTab {
                    id: two,
                    name: None,
                    panes: vec![
                        SavedPane {
                            resume: Some(Resume {
                                command: vec!["copilot".to_owned()],
                                directory: None,
                                reported: false,
                                user: 1000,
                            }),
                            ..SavedPane::default()
                        },
                        SavedPane {
                            directory: Some(tmp.to_owned()),
                            ..SavedPane::default()
                        },
                    ],
                    layout: saved_layout(&halves),
                    focused: 1,
                },
            ],
            active: Some(two),
        };
        let record = Record {
            owner: 42,
            started: 7,
            group: 42,
            command: vec!["copilot".to_owned()],
            directory: None,
            reported: false,
        };
        let other = Record {
            command: vec!["copilot".to_owned(), "--resume".to_owned()],
            ..record.clone()
        };
        // The tabs as they were written are the same session, whatever the
        // process that reported the command.
        let written: Written<'_> = vec![
            (
                (one, Some("logs"), &lone, 0),
                vec![(Some(home), Some(SESSION), None)],
            ),
            (
                (two, None, &halves, 1),
                vec![(None, None, Some((&record, 1000))), (Some(tmp), None, None)],
            ),
        ];
        assert!(check(&last, &written, Some(two)));
        // Each change of a tab, of a pane, of the splits or of the focus
        // makes another one.
        let mut renamed = written.clone();
        renamed[0].0.1 = Some("build");
        let mut moved = written.clone();
        moved[0].1[0].0 = Some(tmp);
        let mut ended = written.clone();
        ended[0].1[0].1 = None;
        let mut added = written.clone();
        added[1].1.push((None, None, None));
        let mut resized = written.clone();
        resized[1].0.2 = &quarter;
        let mut turned = written.clone();
        turned[1].0.2 = &down;
        let mut refocused = written.clone();
        refocused[1].0.3 = 0;
        for changed in [renamed, moved, ended, added, resized, turned, refocused] {
            assert!(!check(&last, &changed, Some(two)));
        }
        for resume in [None, Some((&other, 1000)), Some((&record, 1001))] {
            let mut changed = written.clone();
            changed[1].1[0].2 = resume;
            assert!(!check(&last, &changed, Some(two)));
        }
        // So does another tab, another order or another active tab.
        let mut opened = written.clone();
        opened.push(((TabId::new(), None, &lone, 0), vec![(None, None, None)]));
        assert!(!check(&last, &opened, Some(two)));
        let reordered = vec![written[1].clone(), written[0].clone()];
        assert!(!check(&last, &reordered, Some(two)));
        assert!(!check(&last, &written, Some(one)));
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
            panes: vec![SavedPane::default()],
            layout: SavedLayout::Pane(0),
            focused: 0,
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
