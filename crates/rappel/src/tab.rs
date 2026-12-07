use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use rappel_linux::Scopes;
use rappel_pty::{Shell, Size};
use rappel_store::TabId;
use rappel_ui::{TerminalView, Theme};
use rappel_vt::{Colors, Snapshot, Terminal};

use crate::{
    Error,
    busy::{self, Busy, Ringer},
    claude,
    io::Io,
    marks::Marks,
    resume::Records,
};

const UNTITLED: &str = "Terminal";
const LOCALHOST: &str = "localhost";

pub struct Tab {
    pub id: TabId,
    pub io: Io,
    pub view: TerminalView,
    pub snapshot: Snapshot,
    pub spawned: Instant,
    pub pid: u32,
    pub title: Option<String>,
    pub name: Option<String>,
    pub directory: Option<PathBuf>,
    pub known_directory: Option<PathBuf>,
    pub claude_session: Option<String>,
    pub resumes_until: Option<Instant>,
    pub records: Option<Records>,
    pub marks: Marks,
}

impl Tab {
    pub fn start(
        (grid, dir, term, programs): (Size, Option<&Path>, &str, bool),
        colors: Colors,
        theme: &Theme,
        focused: bool,
        scopes: &Scopes,
        waker: impl Fn() + Send + 'static,
    ) -> Result<Tab, Error> {
        let records = programs.then(Records::new).flatten();
        let mut terminal = Terminal::new(grid.cols, grid.rows);
        terminal.set_colors(colors);
        terminal.set_focus(focused);
        terminal.set_resume_reports(records.is_some());
        let size = Size {
            cols: terminal.cols(),
            rows: terminal.rows(),
            width: 0,
            height: 0,
        };
        let token = records.as_ref().map(Records::token);
        let shell = Shell::spawn(std::env::vars_os(), size, dir, term, token)?;
        let pid = shell.pid();
        tracing::info!(pid, cols = size.cols, rows = size.rows, "the shell started");
        scopes.add(pid, shell.program());
        let io = Io::start(shell, terminal, waker)?;
        let mut view = TerminalView::new(theme.clone());
        view.set_focus(focused);
        Ok(Tab {
            id: TabId::new(),
            io,
            view,
            snapshot: Snapshot::default(),
            spawned: Instant::now(),
            pid,
            title: None,
            name: None,
            directory: None,
            known_directory: dir
                .map(Path::to_owned)
                .or_else(|| std::env::current_dir().ok()),
            claude_session: None,
            resumes_until: None,
            records,
            marks: Marks::default(),
        })
    }

    pub fn label(&self) -> &str {
        label(self.name.as_deref().or(self.title.as_deref()))
    }

    pub fn rename(&mut self, name: &str) {
        self.name = given(name);
    }

    pub fn busy(&self) -> Option<Busy> {
        busy::foreground(self.pid)
    }

    pub fn ringer(&self) -> Option<Ringer> {
        busy::ringer(self.pid)
    }

    pub fn working_directory(&self) -> Option<PathBuf> {
        directory(self.directory.as_deref(), self.pid)
    }

    pub fn refresh_directory(&mut self) {
        if self.directory.is_some() {
            return;
        }
        if let Ok(dir) = std::fs::read_link(format!("/proc/{}/cwd", self.pid)) {
            self.known_directory = Some(dir);
        }
    }

    pub fn refresh_claude_session(&mut self, on: bool) {
        let found = if on { claude::session(self.pid) } else { None };
        let resuming = on
            && self
                .resumes_until
                .is_some_and(|until| Instant::now() < until);
        let id = found.as_ref().map(|found| found.id.as_str());
        if let Some(found) = &found
            && resumed(id, self.claude_session.as_deref(), resuming)
        {
            tracing::info!(
                session = %found.id,
                name = found.name.as_deref(),
                "a restored tab resumed its Claude Code session"
            );
            self.resumes_until = None;
        }
        let found = found.map(|found| found.id);
        self.claude_session = kept_session(found, self.claude_session.take(), resuming);
    }

    pub fn take_resume_report(&mut self, body: &[u8]) {
        if let Some(records) = &mut self.records
            && records.take_report(body, self.pid)
        {
            self.io.watch_owner(records.watched());
        }
    }

    pub fn resume_owner_gone(&mut self, pid: u32) {
        if let Some(records) = &mut self.records {
            records.owner_exited(pid);
        }
    }

    pub fn stop_keeping_resume(&mut self) {
        if self.records.take().is_some() {
            self.io.watch_owner(None);
            self.io
                .update(|terminal, _| terminal.set_resume_reports(false));
        }
    }

    pub fn hide(&mut self) {
        self.io.set_focus(false);
        self.io.set_visible(false);
        self.view.set_focus(false);
    }

    pub fn show(&mut self, focused: bool, visible: bool) {
        self.io.set_focus(focused);
        self.io.set_visible(visible);
        self.view.set_focus(focused);
        self.view.lay_out_again();
    }
}

fn resumed(found: Option<&str>, restored: Option<&str>, resuming: bool) -> bool {
    resuming && found.is_some() && found == restored
}

fn kept_session(found: Option<String>, restored: Option<String>, resuming: bool) -> Option<String> {
    found.or(restored.filter(|_| resuming))
}

fn label(title: Option<&str>) -> &str {
    title.filter(|title| !title.is_empty()).unwrap_or(UNTITLED)
}

fn given(name: &str) -> Option<String> {
    (!name.trim().is_empty()).then(|| name.to_owned())
}

fn directory(reported: Option<&Path>, pid: u32) -> Option<PathBuf> {
    if let Some(dir) = reported.filter(|dir| dir.is_dir()) {
        return Some(dir.to_owned());
    }
    let dir = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    dir.is_dir().then_some(dir)
}

pub fn is_local(host: &str, hostname: &str) -> bool {
    host.is_empty() || host == LOCALHOST || host == hostname
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

pub fn after_removal(active: usize, removed: usize, left: usize) -> usize {
    if removed < active {
        active - 1
    } else {
        active.min(left.saturating_sub(1))
    }
}

pub fn neighbor(active: usize, count: usize, forward: bool) -> usize {
    match (forward, active) {
        (true, _) if active + 1 >= count => 0,
        (true, _) => active + 1,
        (false, 0) => count.saturating_sub(1),
        (false, _) => active - 1,
    }
}

pub fn moved(active: usize, count: usize, right: bool) -> Option<usize> {
    if right {
        (active + 1 < count).then_some(active + 1)
    } else {
        active.checked_sub(1)
    }
}

pub fn reordered(active: usize, from: usize, to: usize) -> usize {
    if active == from {
        to
    } else if from < active && active <= to {
        active - 1
    } else if to <= active && active < from {
        active + 1
    } else {
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises which tab shows after a tab goes.
    // Simulates closing a tab left of the active one, the active one in
    // the middle, the active one at the end, and one right of it.
    #[test]
    fn shows_the_tab_that_takes_the_place_of_the_closed_one() {
        // Closing a tab on its left moves the active tab one place left.
        assert_eq!(after_removal(2, 0, 3), 1);
        // Closing the active tab shows the one that takes its place, or
        // the one on its left when it was the last.
        assert_eq!(after_removal(1, 1, 2), 1);
        assert_eq!(after_removal(2, 2, 2), 1);
        // Closing a tab on its right changes nothing.
        assert_eq!(after_removal(0, 2, 3), 0);
    }

    // Exercises switching and moving tabs with the keys.
    // Simulates Ctrl+Page Up and Down at both ends of three tabs, and
    // Ctrl+Shift+Page Up and Down there.
    #[test]
    fn switches_around_the_ends_and_moves_up_to_them() {
        // Switching goes around the ends, as Guake's keys do.
        assert_eq!(neighbor(2, 3, true), 0);
        assert_eq!(neighbor(0, 3, false), 2);
        assert_eq!(neighbor(1, 3, true), 2);
        // Moving stops at the ends.
        assert_eq!(moved(2, 3, true), None);
        assert_eq!(moved(0, 3, false), None);
        assert_eq!(moved(1, 3, false), Some(0));
    }

    // Exercises which tab shows after a drag reorders the tabs.
    // Simulates the shown tab dropped elsewhere, and another tab dropped
    // past the shown one from either side, and on the same side.
    #[test]
    fn keeps_the_shown_tab_through_a_reorder() {
        // The dropped tab, when it shows, goes where it was dropped.
        assert_eq!(reordered(1, 1, 3), 3);
        // A tab moved past the shown one moves it a place the other way.
        assert_eq!(reordered(2, 0, 3), 1);
        assert_eq!(reordered(1, 3, 0), 2);
        // A tab moved on one side of it leaves it alone.
        assert_eq!(reordered(0, 1, 3), 0);
    }

    // Exercises the Claude Code session that a tab keeps at a read.
    // Simulates a read that finds a session, and one that finds none,
    // while a restored tab still resumes its session and after.
    #[test]
    fn keeps_the_restored_session_while_the_tab_resumes_it() {
        let restored = || Some("restored".to_owned());
        let found = || Some("found".to_owned());
        // A session that the read finds is the one kept.
        assert_eq!(kept_session(found(), restored(), true), found());
        assert_eq!(kept_session(found(), restored(), false), found());
        // A read that finds none keeps the restored one only while the
        // tab resumes it.
        assert_eq!(kept_session(None, restored(), true), restored());
        assert_eq!(kept_session(None, restored(), false), None);
    }

    // Exercises the read that tells that a restored tab resumed its
    // session, which logs it once and ends the hold.
    // Simulates reads in the first 30 s of the tab that find the restored
    // session, another one and none, and a read after them.
    #[test]
    fn tells_the_read_that_finds_the_resumed_session() {
        // The restored session, found while the tab resumes it.
        assert!(resumed(Some("restored"), Some("restored"), true));
        // Another session, none, or the restored one after the hold.
        assert!(!resumed(Some("found"), Some("restored"), true));
        assert!(!resumed(None, Some("restored"), true));
        assert!(!resumed(None, None, true));
        assert!(!resumed(Some("restored"), Some("restored"), false));
    }

    // Exercises the label of a tab in the bar and the list.
    // Simulates a tab whose program set no title, one that set an empty
    // title, as OSC 2 without text does, and one that set a title.
    #[test]
    fn calls_a_tab_without_a_title_terminal() {
        assert_eq!(label(None), "Terminal");
        assert_eq!(label(Some("")), "Terminal");
        assert_eq!(label(Some("vim")), "vim");
    }

    // Exercises the name that the user gives a tab.
    // Simulates a name, an empty one and one of spaces.
    #[test]
    fn keeps_a_name_unless_it_is_blank() {
        assert_eq!(given("logs"), Some("logs".to_owned()));
        assert_eq!(given(" logs "), Some(" logs ".to_owned()));
        assert_eq!(given(""), None);
        assert_eq!(given("   "), None);
    }

    // Exercises the directory of a new tab.
    // Simulates a shell that reported its directory with OSC 7, one whose
    // reported directory was removed since, and one that reported none:
    // the last two take the directory of the process from /proc, here the
    // directory of the test.
    #[test]
    fn opens_in_the_reported_directory_or_the_one_of_the_process() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let pid = std::process::id();
        let current = std::env::current_dir().unwrap();
        assert_eq!(directory(Some(manifest), pid).as_deref(), Some(manifest));
        let removed = manifest.join("no such directory");
        assert_eq!(directory(Some(&removed), pid), Some(current.clone()));
        assert_eq!(directory(None, pid), Some(current));
    }

    // Exercises which hosts of OSC 7 count as this machine.
    // Simulates a shell that names no host, localhost, this machine, and
    // another machine over ssh.
    #[test]
    fn takes_working_directories_from_this_machine_only() {
        assert!(is_local("", "box"));
        assert!(is_local("localhost", "box"));
        assert!(is_local("box", "box"));
        assert!(!is_local("server", "box"));
    }
}
