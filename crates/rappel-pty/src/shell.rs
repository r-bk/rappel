use std::{
    ffi::OsString,
    os::fd::{AsFd, BorrowedFd},
    process::Child,
};

use pty_process::blocking::{Command, Pty};
use rustix::{
    io::{Errno, ioctl_fionbio},
    termios::{InputModes, OptionalActions, tcgetattr, tcsetattr},
};

use crate::{Error, env, errors::kind::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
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
}

impl Shell {
    pub fn spawn<I>(env: I, size: Size) -> Result<Self, Error>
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
        let child = Command::new(&program)
            .env_clear()
            .envs(env::child_env(env, &program))
            .spawn(pts)
            .map_err(|error| {
                tracing::warn!(program = %program.display(), %error, "cannot start the shell");
                SPAWN_FAILED
            })?;
        Ok(Self { pty, child })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn master(&self) -> BorrowedFd<'_> {
        self.pty.as_fd()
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

    pub fn resize(&self, size: Size) -> Result<(), Error> {
        self.pty.resize(winsize(size)).map_err(|error| {
            tracing::warn!(%error, "cannot resize the PTY");
            RESIZE_FAILED
        })?;
        Ok(())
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
    pty_process::Size::new(size.rows, size.cols)
}
