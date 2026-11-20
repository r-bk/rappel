use std::time::Instant;

use rappel_pty::{Shell, Size};
use rappel_ui::{TerminalView, Theme};
use rappel_vt::{Colors, Snapshot, Terminal};

use crate::{Error, io::Io};

pub struct Tab {
    pub io: Io,
    pub view: TerminalView,
    pub snapshot: Snapshot,
    pub spawned: Instant,
}

impl Tab {
    pub fn start(
        grid: Size,
        colors: Colors,
        theme: &Theme,
        focused: bool,
        waker: impl Fn() + Send + 'static,
    ) -> Result<Tab, Error> {
        let mut terminal = Terminal::new(grid.cols, grid.rows);
        terminal.set_colors(colors);
        terminal.set_focus(focused);
        let size = Size {
            cols: terminal.cols(),
            rows: terminal.rows(),
        };
        let shell = Shell::spawn(std::env::vars_os(), size, None)?;
        tracing::info!(
            pid = shell.pid(),
            cols = size.cols,
            rows = size.rows,
            "the shell started"
        );
        let io = Io::start(shell, terminal, waker)?;
        let mut view = TerminalView::new(theme.clone());
        view.set_focus(focused);
        Ok(Tab {
            io,
            view,
            snapshot: Snapshot::default(),
            spawned: Instant::now(),
        })
    }
}
