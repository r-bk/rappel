use std::{
    ffi::OsString,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::{Path, PathBuf},
    process::{Child, ExitStatus},
    time::{Duration, Instant},
};

use pty_process::blocking::{Command, Pty};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::{Errno, ioctl_fionbio},
    process::{Pid, PidfdFlags, pidfd_open},
    termios::{InputModes, OptionalActions, tcgetattr, tcgetpgrp, tcsetattr},
};

use crate::{Error, env, errors::kind::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    pub width: u16,
    pub height: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Bytes(usize),
    Empty,
    Closed,
}

pub struct Shell {
    pty: Pty,
    child: Child,
    pidfd: OwnedFd,
    program: PathBuf,
}

impl Shell {
    pub fn spawn<I>(
        env: I,
        size: Size,
        dir: Option<&Path>,
        term: &str,
        token: Option<&str>,
        args: &[OsString],
    ) -> Result<Self, Error>
    where
        I: IntoIterator<Item = (OsString, OsString)>,
    {
        let env: Vec<_> = env.into_iter().collect();
        let program = env::program(&env);
        let (pty, pts) = pty_process::blocking::open().map_err(|error| {
            tracing::warn!(%error, "cannot open a PTY");
            OPEN_FAILED
        })?;
        set_up(&pty, size)?;
        let mut command = Command::new(&program)
            .args(args)
            .env_clear()
            .envs(env::child_env(env, &program, term, token));
        if let Some(dir) = dir {
            command = command.current_dir(dir);
        }
        let mut child = rappel_unsafe::inherit_stdio_only(command)
            .spawn(pts)
            .map_err(|error| {
                tracing::warn!(program = %program.display(), %error, "cannot start the shell");
                SPAWN_FAILED
            })?;
        let pidfd = match pidfd_open(Pid::from_child(&child), PidfdFlags::empty()) {
            Ok(pidfd) => pidfd,
            Err(error) => {
                tracing::warn!(%error, "cannot watch the exit of the shell");
                if let Err(error) = child.kill().and_then(|()| child.wait()) {
                    tracing::warn!(%error, "cannot stop the shell");
                }
                return PIDFD_FAILED.into();
            }
        };
        Ok(Self {
            pty,
            child,
            pidfd,
            program,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn master(&self) -> BorrowedFd<'_> {
        self.pty.as_fd()
    }

    pub fn pidfd(&self) -> BorrowedFd<'_> {
        self.pidfd.as_fd()
    }

    pub fn in_foreground(&self) -> bool {
        tcgetpgrp(&self.pty).is_ok_and(|group| group == Pid::from_child(&self.child))
    }

    pub fn foreground_group(&self) -> Option<u32> {
        let group = tcgetpgrp(&self.pty).ok()?;
        u32::try_from(group.as_raw_nonzero().get()).ok()
    }

    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>, Error> {
        let status = self.child.try_wait().map_err(|error| {
            tracing::warn!(%error, "cannot read the exit status of the shell");
            WAIT_FAILED
        })?;
        Ok(status)
    }

    pub fn read(&self, buf: &mut [u8]) -> Result<Output, Error> {
        loop {
            match rustix::io::read(&self.pty, &mut *buf) {
                Ok(0) | Err(Errno::AGAIN) => return Ok(Output::Empty),
                Ok(n) => return Ok(Output::Bytes(n)),
                Err(Errno::INTR) => {}
                Err(Errno::IO) => return Ok(Output::Closed),
                Err(error) => {
                    tracing::warn!(%error, "cannot read from the PTY");
                    return READ_FAILED.into();
                }
            }
        }
    }

    pub fn write(&self, buf: &[u8]) -> Result<usize, Error> {
        loop {
            match rustix::io::write(&self.pty, buf) {
                Ok(n) => return Ok(n),
                Err(Errno::AGAIN) => return Ok(0),
                Err(Errno::INTR) => {}
                Err(error) => {
                    tracing::warn!(%error, "cannot write to the PTY");
                    return WRITE_FAILED.into();
                }
            }
        }
    }

    pub fn hang_up(self, wait: Duration) -> Result<ExitStatus, Error> {
        let Shell {
            pty,
            mut child,
            pidfd,
            ..
        } = self;
        drop(pty);
        if !exits_within(&pidfd, wait)
            && let Err(error) = child.kill()
        {
            tracing::warn!(%error, "cannot kill the shell");
        }
        let status = child.wait().map_err(|error| {
            tracing::warn!(%error, "cannot read the exit status of the shell");
            WAIT_FAILED
        })?;
        Ok(status)
    }

    pub fn resize(&self, size: Size) -> Result<(), Error> {
        self.pty.resize(winsize(size)).map_err(|error| {
            tracing::warn!(%error, "cannot resize the PTY");
            RESIZE_FAILED
        })?;
        Ok(())
    }
}

fn exits_within(pidfd: &OwnedFd, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(timeout) = Timespec::try_from(left) else {
            return false;
        };
        let mut fds = [PollFd::new(pidfd, PollFlags::IN)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(ready) => return ready > 0,
            Err(Errno::INTR) => {}
            Err(error) => {
                tracing::warn!(%error, "cannot wait for the shell to exit");
                return false;
            }
        }
    }
}

fn set_up(pty: &Pty, size: Size) -> Result<(), Error> {
    pty.resize(winsize(size)).map_err(|error| {
        tracing::warn!(%error, "cannot set the size of a new PTY");
        SETUP_FAILED
    })?;
    let mut termios = tcgetattr(pty).map_err(|error| {
        tracing::warn!(%error, "cannot read the modes of a new PTY");
        SETUP_FAILED
    })?;
    termios.input_modes |= InputModes::IUTF8;
    tcsetattr(pty, OptionalActions::Now, &termios).map_err(|error| {
        tracing::warn!(%error, "cannot set IUTF8 on a new PTY");
        SETUP_FAILED
    })?;
    ioctl_fionbio(pty, true).map_err(|error| {
        tracing::warn!(%error, "cannot make a new PTY non-blocking");
        SETUP_FAILED
    })?;
    Ok(())
}

fn winsize(size: Size) -> pty_process::Size {
    pty_process::Size::new_with_pixel(size.rows, size.cols, size.width, size.height)
}
