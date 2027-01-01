use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

use flate2::{Compression, write::GzEncoder};
use tar::{Builder, Header};

use super::Part;

const MODE: u32 = 0o600;

pub fn write(path: &Path, dir: &str, parts: &[Part], time: u64) -> io::Result<()> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(MODE)
        .open(path)?;
    let packed = pack(file, dir, parts, time);
    if packed.is_err() {
        let _ = fs::remove_file(path);
    }
    packed
}

fn pack(file: impl Write, dir: &str, parts: &[Part], time: u64) -> io::Result<()> {
    let mut archive = Builder::new(GzEncoder::new(file, Compression::default()));
    for part in parts {
        let mut header = Header::new_gnu();
        header.set_size(part.text.len() as u64);
        header.set_mode(MODE);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(time);
        archive.append_data(
            &mut header,
            format!("{dir}/{}", part.name),
            part.text.as_bytes(),
        )?;
    }
    archive.into_inner()?.finish()?.flush()
}

#[cfg(test)]
mod tests {
    use std::{io::Read, os::unix::fs::MetadataExt};

    use flate2::read::GzDecoder;
    use tar::Archive;

    use super::*;

    fn parts() -> Vec<Part> {
        vec![
            Part::new("description.txt", "", "It hangs.\n".to_owned()),
            Part::new("log.txt", "", "line\n".repeat(1000)),
        ]
    }

    // Exercises the file of rappel report.
    // Simulates a report of two parts, read back from the disk, and a second
    // one for the same path.
    #[test]
    fn writes_a_private_archive_and_replaces_none() {
        let dir = std::env::temp_dir().join(format!("rappel-archive-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("report.tar.gz");
        write(&path, "rappel-report-7f3a", &parts(), 1_798_790_400).unwrap();
        // Its owner alone may read the file.
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, MODE);
        // The parts come back from a directory of the report, without the
        // user and the group that wrote them.
        let mut archive = Archive::new(GzDecoder::new(fs::File::open(&path).unwrap()));
        let read: Vec<(String, String)> = archive
            .entries()
            .unwrap()
            .map(|entry| {
                let mut entry = entry.unwrap();
                assert_eq!(entry.header().uid().unwrap(), 0);
                assert_eq!(entry.header().mtime().unwrap(), 1_798_790_400);
                let name = entry.path().unwrap().display().to_string();
                let mut text = String::new();
                entry.read_to_string(&mut text).unwrap();
                (name, text)
            })
            .collect();
        let named = |name: &str| format!("rappel-report-7f3a/{name}");
        assert_eq!(
            read,
            [
                (named("description.txt"), "It hangs.\n".to_owned()),
                (named("log.txt"), "line\n".repeat(1000)),
            ]
        );
        // A second report leaves the first one as it is.
        let before = fs::read(&path).unwrap();
        let error = write(&path, "other", &[], 0).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises a report that does not fit on the disk.
    // Simulates a file that takes no data.
    #[test]
    fn fails_when_the_file_takes_no_data() {
        // Linux has such a file, and the error of the write comes back.
        let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let error = pack(full, "rappel-report-7f3a", &parts(), 0).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    }
}
