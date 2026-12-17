use std::{
    collections::HashMap,
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    thread,
};

use rustix::fs::{FileType, Mode, OFlags};
use zbus::{Connection, Fd, Variant};

use crate::{Error, errors::kind::*, portal::call};

const OPEN_URI: &str = "org.freedesktop.portal.OpenURI";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Uri(String),
    File(PathBuf),
}

pub(crate) fn spawn(target: Target, token: Option<String>) {
    let spawned = thread::Builder::new()
        .name("dbus-link-open".to_owned())
        .spawn(move || {
            if let Err(error) = zbus::block_on(open(&target, token)) {
                tracing::warn!(%error, "the desktop portal cannot open the link");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot start the D-Bus thread, so the link does not open");
    }
}

async fn open(target: &Target, token: Option<String>) -> Result<(), Error> {
    let bus = Connection::session().await.map_err(|error| {
        tracing::warn!(%error, "cannot connect to the session bus");
        NO_SESSION_BUS
    })?;
    let mut options = HashMap::new();
    if let Some(token) = &token {
        options.insert("activation_token", Variant::from(token.as_str()));
    }
    match target {
        Target::Uri(uri) => {
            tracing::info!(
                scheme = uri.split(':').next(),
                token = token.is_some(),
                "rappel asks the desktop portal to open a link"
            );
            call(&bus, OPEN_URI, "OpenURI", &("", uri.as_str(), options)).await?;
        }
        Target::File(path) => {
            let Some(file) = file(path) else {
                return Ok(());
            };
            tracing::info!(
                token = token.is_some(),
                "rappel asks the desktop portal to open a file"
            );
            call(&bus, OPEN_URI, "OpenFile", &("", Fd::from(&file), options)).await?;
        }
    }
    tracing::info!("the desktop portal took the link");
    Ok(())
}

fn file(path: &Path) -> Option<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
    let opened = rustix::fs::open(path, flags, Mode::empty()).and_then(|file| {
        let kind = FileType::from_raw_mode(rustix::fs::fstat(&file)?.st_mode);
        Ok((file, kind))
    });
    match opened {
        Ok((file, FileType::RegularFile | FileType::Directory)) => Some(file),
        Ok(_) => {
            tracing::warn!(
                "the file of a link is neither a regular file nor a directory, so it stays closed"
            );
            None
        }
        Err(error) => {
            tracing::warn!(%error, "the file of a link cannot be opened");
            None
        }
    }
}
