use std::{
    ffi::{OsStr, OsString},
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use rustix::{
    fd::OwnedFd,
    fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags},
    io::Errno,
};

const DIRECTORY: WatchFlags = WatchFlags::CREATE
    .union(WatchFlags::DELETE)
    .union(WatchFlags::MOVED_FROM)
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::CLOSE_WRITE)
    .union(WatchFlags::DELETE_SELF)
    .union(WatchFlags::MOVE_SELF)
    .union(WatchFlags::ONLYDIR);
const ANCESTOR: WatchFlags = WatchFlags::CREATE
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::DELETE_SELF)
    .union(WatchFlags::MOVE_SELF)
    .union(WatchFlags::ONLYDIR);
const FILE: WatchFlags = WatchFlags::CLOSE_WRITE
    .union(WatchFlags::ATTRIB)
    .union(WatchFlags::DELETE_SELF)
    .union(WatchFlags::MOVE_SELF);
const BUFFER_BYTES: usize = 4096;

pub struct Watch {
    fd: OwnedFd,
    path: PathBuf,
    watches: Vec<i32>,
    name: Option<OsString>,
}

impl Watch {
    pub fn new(path: &Path) -> Option<Watch> {
        let path = match std::path::absolute(path) {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "rappel cannot find this file to watch it");
                return None;
            }
        };
        let fd = match inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK) {
            Ok(fd) => fd,
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "rappel cannot watch this file");
                return None;
            }
        };
        let mut watch = Watch {
            fd,
            path,
            watches: Vec::new(),
            name: None,
        };
        watch.rewatch();
        Some(watch)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn fd(&self) -> &OwnedFd {
        &self.fd
    }

    pub(crate) fn changed(&mut self) -> bool {
        let mut buffer = [MaybeUninit::uninit(); BUFFER_BYTES];
        let mut reader = inotify::Reader::new(&self.fd, &mut buffer);
        let mut changed = false;
        loop {
            match reader.next() {
                Ok(event) => {
                    changed |= matters(
                        &self.watches,
                        self.name.as_deref(),
                        event.wd(),
                        event.events(),
                        event
                            .file_name()
                            .map(|name| OsStr::from_bytes(name.to_bytes())),
                    );
                }
                Err(Errno::INTR) => {}
                Err(_) => break,
            }
        }
        if changed {
            self.rewatch();
        }
        changed
    }

    fn rewatch(&mut self) {
        for _ in 0..self.path.ancestors().count() {
            if self.watch_nearest() {
                return;
            }
        }
    }

    fn watch_nearest(&mut self) -> bool {
        for wd in self.watches.drain(..) {
            let _ = inotify::remove_watch(&self.fd, wd);
        }
        self.name = None;
        let mut name = self.path.file_name();
        let mut directory = self.path.parent();
        let mut nearest = true;
        while let Some(at) = directory {
            let flags = if nearest { DIRECTORY } else { ANCESTOR };
            match inotify::add_watch(&self.fd, at, flags) {
                Ok(wd) => {
                    self.watches.push(wd);
                    self.name = name.map(OsStr::to_owned);
                    if !nearest {
                        return name.is_none_or(|name| !at.join(name).exists());
                    }
                    if let Ok(wd) = inotify::add_watch(&self.fd, &self.path, FILE) {
                        self.watches.push(wd);
                    }
                    return true;
                }
                Err(Errno::NOENT | Errno::NOTDIR) => {
                    name = at.file_name();
                    directory = at.parent();
                    nearest = false;
                }
                Err(error) => {
                    tracing::warn!(path = %self.path.display(), directory = %at.display(), %error, "rappel cannot watch the directory of this file");
                    return true;
                }
            }
        }
        tracing::warn!(path = %self.path.display(), "rappel finds no directory on the path of this file to watch");
        true
    }
}

fn matters(
    watches: &[i32],
    name: Option<&OsStr>,
    wd: i32,
    flags: ReadFlags,
    file: Option<&OsStr>,
) -> bool {
    if flags.contains(ReadFlags::QUEUE_OVERFLOW) {
        return true;
    }
    if flags.contains(ReadFlags::IGNORED) || !watches.contains(&wd) {
        return false;
    }
    match file {
        Some(file) => name == Some(file),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, os::unix::fs::symlink};

    use super::*;

    fn scratch(case: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("rappel-watch-{}-{case}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    // Exercises a file that an editor writes in place.
    // Simulates `echo >>` and editors that rewrite the same file.
    #[test]
    fn notices_a_write_in_place() {
        // Watch a file that exists.
        let dir = scratch("in-place");
        let path = dir.join("config.kdl");
        fs::write(&path, "opacity 1.0\n").unwrap();
        let mut watch = Watch::new(&path).unwrap();
        // Nothing has changed yet.
        assert!(!watch.changed());
        // A write into the file is a change, and only one.
        fs::write(&path, "opacity 0.8\n").unwrap();
        assert!(watch.changed());
        assert!(!watch.changed());
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises a file that an editor replaces.
    // Simulates editors that write a new file and rename it over the old
    // one, then a later write into the new file.
    #[test]
    fn follows_a_file_renamed_over_the_old_one() {
        // Watch a file that exists.
        let dir = scratch("rename");
        let path = dir.join("config.kdl");
        fs::write(&path, "opacity 1.0\n").unwrap();
        let mut watch = Watch::new(&path).unwrap();
        // A new file renamed over it is a change.
        let new = dir.join("config.kdl.new");
        fs::write(&new, "opacity 0.8\n").unwrap();
        assert!(!watch.changed());
        fs::rename(&new, &path).unwrap();
        assert!(watch.changed());
        // A write into the new file is a change too.
        fs::write(&path, "opacity 0.5\n").unwrap();
        assert!(watch.changed());
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises a file whose directories do not exist yet.
    // Simulates a user who makes the directory of the config file and then
    // the file, after rappel started.
    #[test]
    fn waits_for_missing_directories() {
        // Watch a file two directories below one that exists.
        let dir = scratch("missing");
        let path = dir.join("one/two/config.kdl");
        let mut watch = Watch::new(&path).unwrap();
        // Another directory beside the first is no change.
        fs::create_dir(dir.join("other")).unwrap();
        assert!(!watch.changed());
        // Each directory on the path is one, and so is the file.
        fs::create_dir(dir.join("one")).unwrap();
        assert!(watch.changed());
        fs::create_dir(dir.join("one/two")).unwrap();
        assert!(watch.changed());
        fs::write(&path, "opacity 0.8\n").unwrap();
        assert!(watch.changed());
        // From then on a write into the file is a change.
        fs::write(&path, "opacity 0.5\n").unwrap();
        assert!(watch.changed());
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises a config file that is a symbolic link.
    // Simulates dotfiles kept in a repository elsewhere, edited in place
    // and replaced there by an editor.
    #[test]
    fn follows_a_symbolic_link() {
        // Watch a link to a file in another directory.
        let dir = scratch("link");
        let target = dir.join("dotfiles/config.kdl");
        fs::create_dir_all(dir.join("dotfiles")).unwrap();
        fs::create_dir_all(dir.join("rappel")).unwrap();
        fs::write(&target, "opacity 1.0\n").unwrap();
        let path = dir.join("rappel/config.kdl");
        symlink(&target, &path).unwrap();
        let mut watch = Watch::new(&path).unwrap();
        // A write into the target is a change.
        fs::write(&target, "opacity 0.8\n").unwrap();
        assert!(watch.changed());
        // A new target renamed over the old one is a change, and so is a
        // write into it.
        let new = dir.join("dotfiles/config.kdl.new");
        fs::write(&new, "opacity 0.5\n").unwrap();
        fs::rename(&new, &target).unwrap();
        assert!(watch.changed());
        fs::write(&target, "opacity 0.4\n").unwrap();
        assert!(watch.changed());
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the removal of the file and changes beside it.
    // Simulates a user who deletes the config file, in a directory where
    // other files change too.
    #[test]
    fn notices_a_removal_and_nothing_else() {
        // Watch a file beside another one.
        let dir = scratch("removal");
        let path = dir.join("config.kdl");
        fs::write(&path, "opacity 1.0\n").unwrap();
        fs::write(dir.join("notes.txt"), "").unwrap();
        let mut watch = Watch::new(&path).unwrap();
        // A write into the other file is no change.
        fs::write(dir.join("notes.txt"), "more").unwrap();
        assert!(!watch.changed());
        // Removing the watched file is one.
        fs::remove_file(&path).unwrap();
        assert!(watch.changed());
        assert!(!watch.changed());
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the events that decide a change.
    // Simulates an overflowed queue, the events that removing a watch
    // leaves behind, events of a watch that was replaced, and events about
    // other names.
    #[test]
    fn tells_which_events_matter() {
        let name = Some(OsStr::new("config.kdl"));
        let other = Some(OsStr::new("notes.txt"));
        // An overflow matters whatever its watch.
        assert!(matters(&[1], name, -1, ReadFlags::QUEUE_OVERFLOW, None));
        // The end of a watch, and any event of an old watch, do not.
        assert!(!matters(&[1], name, 1, ReadFlags::IGNORED, None));
        assert!(!matters(&[2], name, 1, ReadFlags::CLOSE_WRITE, name));
        // An event about the awaited name matters, about another name not.
        assert!(matters(&[1], name, 1, ReadFlags::CLOSE_WRITE, name));
        assert!(!matters(&[1], name, 1, ReadFlags::CLOSE_WRITE, other));
        // An event about the watched file or directory itself matters.
        assert!(matters(&[1, 2], name, 2, ReadFlags::ATTRIB, None));
    }
}
