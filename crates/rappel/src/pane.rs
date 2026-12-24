use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use rappel_linux::Scopes;
use rappel_pty::Shell;
use rappel_ui::{TerminalView, Theme};
use rappel_vt::{Colors, Snapshot};

use crate::{
    Error, Sync,
    busy::{self, Busy, Ringer},
    claude,
    io::{self, Grid, Io},
    marks::Marks,
    resume::{self, Records},
    shell,
};

#[derive(Clone, Copy)]
pub struct Launch<'a> {
    pub term: &'a str,
    pub programs: bool,
    pub integration: bool,
}

pub struct Pane {
    pub io: Io,
    pub view: TerminalView,
    pub snapshot: Snapshot,
    pub grid: Grid,
    pub sync: Sync,
    pub spawned: Instant,
    pub pid: u32,
    pub title: Option<String>,
    pub directory: Option<PathBuf>,
    pub known_directory: Option<PathBuf>,
    pub claude_session: Option<String>,
    pub resumes_until: Option<Instant>,
    pub records: Option<Records>,
    pub marks: Marks,
}

impl Pane {
    pub fn start(
        (grid, dir, launch): (Grid, Option<&Path>, Launch<'_>),
        colors: Colors,
        theme: &Theme,
        focused: bool,
        scopes: &Scopes,
        waker: impl Fn() + Send + 'static,
    ) -> Result<Pane, Error> {
        let mut records = launch.programs.then(Records::new).flatten();
        let mut terminal = grid.terminal();
        terminal.set_colors(colors);
        terminal.set_focus(focused);
        terminal.set_resume_reports(records.is_some());
        let size = io::pty_size(&terminal, grid.cell);
        let token = records.as_ref().map(Records::token);
        let mut env = std::env::vars_os().collect();
        let args = match launch.integration {
            true => shell::integrate(&mut env, resume::files_dir().as_deref()),
            false => Vec::new(),
        };
        let shell = Shell::spawn(env, size, dir, launch.term, token, &args)?;
        let pid = shell.pid();
        if let Some(records) = &mut records {
            records.set_shell(pid);
        }
        tracing::info!(pid, cols = size.cols, rows = size.rows, "the shell started");
        scopes.add(pid, shell.program());
        let io = Io::start(shell, terminal, waker)?;
        let mut view = TerminalView::new(theme.clone());
        view.set_focus(focused);
        Ok(Pane {
            io,
            view,
            snapshot: Snapshot::default(),
            grid,
            sync: Sync::Off,
            spawned: Instant::now(),
            pid,
            title: None,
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

    pub fn resize(&mut self, grid: Grid) -> bool {
        if self.grid == grid {
            return false;
        }
        self.grid = grid;
        self.io.resize(grid);
        true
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
        let over = on && !resuming && self.resumes_until.take().is_some();
        if over
            && found.is_none()
            && let Some(session) = &self.claude_session
        {
            tracing::warn!(
                %session,
                "no Claude Code runs the session of a restored pane, so rappel forgets it"
            );
        }
        let id = found.as_ref().map(|found| found.id.as_str());
        if let Some(found) = &found
            && resumed(id, self.claude_session.as_deref(), resuming)
        {
            tracing::info!(
                session = %found.id,
                name = found.name.as_deref(),
                "a restored pane resumed its Claude Code session"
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
            records.owner_gone(pid);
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
    }
}

fn resumed(found: Option<&str>, restored: Option<&str>, resuming: bool) -> bool {
    resuming && found.is_some() && found == restored
}

fn kept_session(found: Option<String>, restored: Option<String>, resuming: bool) -> Option<String> {
    found.or(restored.filter(|_| resuming))
}

fn directory(reported: Option<&Path>, pid: u32) -> Option<PathBuf> {
    if let Some(dir) = reported.filter(|dir| dir.is_dir()) {
        return Some(dir.to_owned());
    }
    let dir = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    dir.is_dir().then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
