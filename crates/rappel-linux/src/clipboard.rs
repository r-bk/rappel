use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    os::fd::OwnedFd,
    rc::Rc,
};

use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use smithay_client_toolkit::reexports::calloop::{
    Interest, LoopHandle, Mode, PostAction, generic::Generic,
};

pub(crate) const OFFERED: [&str; 5] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "TEXT",
    "STRING",
];
const PREFERRED: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];
const CHUNK: u64 = 1 << 20;
const LIMIT: usize = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Clipboard,
    Primary,
}

pub(crate) fn newer(serial: u32, than: u32) -> bool {
    than.wrapping_sub(serial) >= u32::MAX / 2
}

pub(crate) fn preferred(offered: &[String]) -> Option<&'static str> {
    PREFERRED
        .into_iter()
        .find(|mime| offered.iter().any(|offer| offer == mime))
}

pub(crate) fn send<S: 'static>(handle: &LoopHandle<'static, S>, fd: OwnedFd, text: Rc<[u8]>) {
    if let Err(error) = nonblocking(&fd) {
        tracing::warn!(%error, "rappel cannot send the copied text");
        return;
    }
    let mut written = 0;
    let source = Generic::new(File::from(fd), Interest::WRITE, Mode::Level);
    if let Err(error) = handle.insert_source(source, move |_, file, _| {
        Ok(write_some(file, &text, &mut written))
    }) {
        tracing::warn!(%error, "rappel cannot send the copied text");
    }
}

pub(crate) fn receive<S: 'static>(
    handle: &LoopHandle<'static, S>,
    fd: OwnedFd,
    mut done: impl FnMut(&mut S, String) + 'static,
) {
    if let Err(error) = nonblocking(&fd) {
        tracing::warn!(%error, "rappel cannot read the pasted or dropped text");
        return;
    }
    let mut bytes = Vec::new();
    let source = Generic::new(File::from(fd), Interest::READ, Mode::Level);
    if let Err(error) = handle.insert_source(source, move |_, file, state| {
        Ok(match read_some(file, &mut bytes, LIMIT) {
            Progress::More => PostAction::Continue,
            Progress::End => {
                done(state, String::from_utf8_lossy(&bytes).into_owned());
                PostAction::Remove
            }
            Progress::Failed => PostAction::Remove,
        })
    }) {
        tracing::warn!(%error, "rappel cannot read the pasted or dropped text");
    }
}

fn nonblocking(fd: &OwnedFd) -> rustix::io::Result<()> {
    fcntl_setfl(fd, fcntl_getfl(fd)? | OFlags::NONBLOCK)
}

fn write_some(mut file: &File, text: &[u8], written: &mut usize) -> PostAction {
    while let Some(rest) = text.get(*written..).filter(|rest| !rest.is_empty()) {
        match file.write(rest) {
            Ok(0) => break,
            Ok(count) => *written += count,
            Err(error) if error.kind() == ErrorKind::WouldBlock => return PostAction::Continue,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                tracing::info!(%error, "a program stopped reading the copied text");
                break;
            }
        }
    }
    PostAction::Remove
}

#[derive(Debug, PartialEq, Eq)]
enum Progress {
    More,
    End,
    Failed,
}

fn read_some(file: &File, bytes: &mut Vec<u8>, limit: usize) -> Progress {
    let progress = loop {
        match file.take(CHUNK).read_to_end(bytes) {
            Ok(count) if count as u64 == CHUNK => break Progress::More,
            Ok(_) => break Progress::End,
            Err(error) if error.kind() == ErrorKind::WouldBlock => break Progress::More,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                tracing::info!(%error, "rappel cannot read the pasted or dropped text");
                break Progress::Failed;
            }
        }
    };
    if progress != Progress::Failed && bytes.len() > limit {
        tracing::info!(
            limit,
            "the pasted or dropped text is larger than rappel takes, so rappel leaves it out"
        );
        return Progress::Failed;
    }
    progress
}

#[cfg(test)]
mod tests {
    use std::io::pipe;

    use super::*;

    // Exercises the choice of a type to paste.
    // Simulates a GTK program, which offers UTF-8 text among other types,
    // an X11 program through Xwayland, which offers its atoms, and an
    // image editor, which offers no text.
    #[test]
    fn prefers_utf_8_text() {
        let offer = |types: &[&str]| types.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        // UTF-8 text wins over plain text, wherever it is offered.
        let gtk = offer(&["text/plain", "text/plain;charset=utf-8", "TEXT"]);
        assert_eq!(preferred(&gtk), Some("text/plain;charset=utf-8"));
        // UTF8_STRING wins over the other atoms of X11.
        let x11 = offer(&["STRING", "TEXT", "UTF8_STRING"]);
        assert_eq!(preferred(&x11), Some("UTF8_STRING"));
        // No text, no paste.
        assert_eq!(preferred(&offer(&["image/png"])), None);
    }

    // Exercises sending copied text into a pipe that fills.
    // Simulates a program that pastes more than the pipe holds, reads it
    // in two parts, and one that closes the pipe before it reads all.
    #[test]
    fn sends_the_copied_text_as_the_pipe_takes_it() {
        let text = vec![b'x'; 100 << 10];
        // The pipe takes what it holds, and the sender waits for room.
        let (mut reader, writer) = pipe().unwrap();
        let writer = OwnedFd::from(writer);
        nonblocking(&writer).unwrap();
        let file = File::from(writer);
        let mut written = 0;
        assert_eq!(write_some(&file, &text, &mut written), PostAction::Continue);
        assert!(written > 0 && written < text.len());
        // Once the program reads, the rest goes, and the sender is done.
        let mut read = vec![0; written];
        reader.read_exact(&mut read).unwrap();
        assert_eq!(write_some(&file, &text, &mut written), PostAction::Remove);
        assert_eq!(written, text.len());
        // A program that closes the pipe ends the sending too.
        drop(reader);
        let mut written = 0;
        assert_eq!(write_some(&file, &text, &mut written), PostAction::Remove);
    }

    // Exercises reading pasted text from a pipe.
    // Simulates a program that writes part of the text, then the rest and
    // closes the pipe, and text that is not UTF-8.
    #[test]
    fn reads_the_pasted_text_until_the_end() {
        let (reader, mut writer) = pipe().unwrap();
        let reader = OwnedFd::from(reader);
        nonblocking(&reader).unwrap();
        let file = File::from(reader);
        let mut bytes = Vec::new();
        // Nothing written yet waits for more.
        assert_eq!(read_some(&file, &mut bytes, LIMIT), Progress::More);
        // A part of the text waits for the rest.
        writer.write_all(b"ls ").unwrap();
        assert_eq!(read_some(&file, &mut bytes, LIMIT), Progress::More);
        // The rest and the end of the pipe finish it.
        writer.write_all(b"-l \xff").unwrap();
        drop(writer);
        assert_eq!(read_some(&file, &mut bytes, LIMIT), Progress::End);
        assert_eq!(String::from_utf8_lossy(&bytes), "ls -l \u{fffd}");
    }

    // Exercises the cap on the size of a paste.
    // Simulates a program that offers more text than rappel takes: the
    // paste is dropped whole, not cut, so that no part of it runs.
    #[test]
    fn drops_a_paste_past_the_limit() {
        let (reader, mut writer) = pipe().unwrap();
        let reader = OwnedFd::from(reader);
        nonblocking(&reader).unwrap();
        let file = File::from(reader);
        let mut bytes = Vec::new();
        // Text up to the limit waits for more.
        writer.write_all(b"12345678").unwrap();
        assert_eq!(read_some(&file, &mut bytes, 8), Progress::More);
        // One byte more drops it.
        writer.write_all(b"9").unwrap();
        assert_eq!(read_some(&file, &mut bytes, 8), Progress::Failed);
    }

    // Exercises the order of serials, which Mutter compares with wrapping
    // arithmetic to tell whether a selection may replace the one it has.
    // Simulates the same serial, the next one, an older one, and serials
    // across the wrap of 32 bits.
    #[test]
    fn tells_a_newer_serial() {
        assert!(!newer(7, 7));
        assert!(newer(8, 7));
        assert!(!newer(6, 7));
        assert!(newer(2, u32::MAX - 1));
        assert!(!newer(u32::MAX - 1, 2));
    }
}
