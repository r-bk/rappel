use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, DirBuilder, OpenOptions},
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

use rusqlite::{Connection, ErrorCode, params};

use crate::{Error, TabId, errors::kind::*};

const VERSION: i64 = 3;
const SCHEMA: &str = "
    CREATE TABLE tabs (
        id BLOB PRIMARY KEY NOT NULL,
        place INTEGER NOT NULL,
        name TEXT,
        directory BLOB,
        active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1)),
        claude_session TEXT,
        resume_command TEXT,
        resume_directory BLOB,
        resume_reported INTEGER,
        resume_user INTEGER
    ) STRICT;
    CREATE UNIQUE INDEX one_active ON tabs (active) WHERE active;
";
const MIGRATIONS: [&str; 2] = [
    "ALTER TABLE tabs ADD COLUMN claude_session TEXT;",
    "ALTER TABLE tabs ADD COLUMN resume_command TEXT;
     ALTER TABLE tabs ADD COLUMN resume_directory BLOB;
     ALTER TABLE tabs ADD COLUMN resume_reported INTEGER;
     ALTER TABLE tabs ADD COLUMN resume_user INTEGER;",
];
const SEPARATOR: &str = "\n";
const BACKUP: &str = ".bak";
const WAL: &str = "-wal";
const SHARED: &str = "-shm";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedTab {
    pub id: TabId,
    pub name: Option<String>,
    pub directory: Option<PathBuf>,
    pub claude_session: Option<String>,
    pub resume: Option<Resume>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    pub command: Vec<String>,
    pub directory: Option<PathBuf>,
    pub reported: bool,
    pub user: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub active: Option<TabId>,
}

pub struct Store {
    connection: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store, Error> {
        match open(path) {
            Err(Opening::Broken(error)) => {
                let kept = beside(path, BACKUP);
                tracing::warn!(
                    path = %path.display(),
                    kept = %kept.display(),
                    %error,
                    "the store is not a database rappel can read, so rappel keeps it aside and starts a new one"
                );
                fs::rename(path, &kept).map_err(|error| {
                    tracing::warn!(path = %path.display(), %error, "cannot keep the broken store aside");
                    OPEN_FAILED
                })?;
                for side in [WAL, SHARED] {
                    let _ = fs::remove_file(beside(path, side));
                }
                open(path).map_err(Opening::into_error)
            }
            opened => opened.map_err(Opening::into_error),
        }
    }

    pub fn session(&self) -> Result<Session, Error> {
        let read = |error: rusqlite::Error| {
            tracing::warn!(%error, "cannot read the tabs from the store");
            READ_FAILED
        };
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, name, directory, active, claude_session,
                     resume_command, resume_directory, resume_reported, resume_user
                 FROM tabs ORDER BY place",
            )
            .map_err(read)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, Vec<u8>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<Vec<u8>>>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    (
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<Vec<u8>>>(6)?,
                        row.get::<_, Option<bool>>(7)?,
                        row.get::<_, Option<u32>>(8)?,
                    ),
                ))
            })
            .map_err(read)?;
        let mut tabs = Vec::new();
        let mut active = None;
        for row in rows {
            let (id, name, directory, flagged, claude_session, resume) = row.map_err(read)?;
            let Ok(id) = <[u8; 16]>::try_from(id) else {
                tracing::warn!(
                    "the store holds a tab whose id is not 16 bytes, so rappel leaves it out"
                );
                continue;
            };
            let id = TabId::from_bytes(id);
            if flagged {
                active = Some(id);
            }
            tabs.push(SavedTab {
                id,
                name,
                directory: directory.map(path),
                claude_session,
                resume: read_resume(resume),
            });
        }
        Ok(Session { tabs, active })
    }

    pub fn save(&mut self, session: &Session) -> Result<(), Error> {
        let write = |error: rusqlite::Error| {
            tracing::warn!(%error, "cannot write the tabs to the store");
            WRITE_FAILED
        };
        let transaction = self.connection.transaction().map_err(write)?;
        let kept: HashSet<[u8; 16]> = session.tabs.iter().map(|tab| tab.id.to_bytes()).collect();
        let stored: Vec<Vec<u8>> = transaction
            .prepare("SELECT id FROM tabs")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get(0))?
                    .collect::<Result<_, _>>()
            })
            .map_err(write)?;
        for id in stored {
            if !<[u8; 16]>::try_from(id.as_slice()).is_ok_and(|id| kept.contains(&id)) {
                transaction
                    .execute("DELETE FROM tabs WHERE id = ?1", [&id])
                    .map_err(write)?;
            }
        }
        transaction
            .execute("UPDATE tabs SET active = 0 WHERE active", [])
            .map_err(write)?;
        for (place, tab) in session.tabs.iter().enumerate() {
            let directory = tab.directory.as_deref().map(bytes);
            let resume = tab
                .resume
                .as_ref()
                .filter(|resume| storable(&resume.command));
            transaction
                .execute(
                    "INSERT INTO tabs (id, place, name, directory, active, claude_session,
                         resume_command, resume_directory, resume_reported, resume_user)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT (id) DO UPDATE SET
                         place = excluded.place,
                         name = excluded.name,
                         directory = excluded.directory,
                         active = excluded.active,
                         claude_session = excluded.claude_session,
                         resume_command = excluded.resume_command,
                         resume_directory = excluded.resume_directory,
                         resume_reported = excluded.resume_reported,
                         resume_user = excluded.resume_user",
                    params![
                        tab.id.to_bytes(),
                        i64::try_from(place).unwrap_or(i64::MAX),
                        tab.name,
                        directory,
                        session.active == Some(tab.id),
                        tab.claude_session,
                        resume.map(|resume| resume.command.join(SEPARATOR)),
                        resume.and_then(|resume| resume.directory.as_deref().map(bytes)),
                        resume.map(|resume| resume.reported),
                        resume.map(|resume| resume.user),
                    ],
                )
                .map_err(write)?;
        }
        transaction.commit().map_err(write)?;
        Ok(())
    }
}

fn path(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(&bytes))
}

fn bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

fn storable(command: &[String]) -> bool {
    !command.is_empty() && command.iter().all(|element| !element.contains(SEPARATOR))
}

type ResumeColumns = (Option<String>, Option<Vec<u8>>, Option<bool>, Option<u32>);

fn read_resume((command, directory, reported, user): ResumeColumns) -> Option<Resume> {
    Some(Resume {
        command: command?.split(SEPARATOR).map(str::to_owned).collect(),
        directory: directory.map(path),
        reported: reported?,
        user: user?,
    })
}

enum Opening {
    Failed(Error),
    Broken(String),
}

impl Opening {
    fn into_error(self) -> Error {
        match self {
            Opening::Failed(error) => error,
            Opening::Broken(error) => {
                tracing::warn!(%error, "the new store cannot be read either");
                OPEN_FAILED.into()
            }
        }
    }
}

fn open(path: &Path) -> Result<Store, Opening> {
    create(path).map_err(|error| {
        tracing::warn!(path = %path.display(), %error, "cannot make the store");
        Opening::Failed(OPEN_FAILED.into())
    })?;
    let connection = Connection::open(path).map_err(|error| {
        tracing::warn!(path = %path.display(), %error, "cannot open the store");
        Opening::Failed(OPEN_FAILED.into())
    })?;
    migrate(&connection)?;
    Ok(Store { connection })
}

pub(crate) fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

pub(crate) fn create(path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
        .map(drop)
}

fn migrate(connection: &Connection) -> Result<(), Opening> {
    let failed = |error: rusqlite::Error| match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => {
            Opening::Broken(error.to_string())
        }
        _ => {
            tracing::warn!(%error, "cannot set up the store");
            Opening::Failed(OPEN_FAILED.into())
        }
    };
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(failed)?;
    if version > VERSION {
        tracing::warn!(
            version,
            "the store comes from a newer rappel, so rappel leaves it alone"
        );
        return Err(Opening::Failed(NEWER_STORE.into()));
    }
    connection
        .pragma_update(None, "journal_mode", "wal")
        .map_err(failed)?;
    connection
        .pragma_update(None, "synchronous", "normal")
        .map_err(failed)?;
    let check: String = connection
        .pragma_query_value(None, "quick_check", |row| row.get(0))
        .map_err(failed)?;
    if check != "ok" {
        return Err(Opening::Broken(check));
    }
    let steps = match version {
        0 => SCHEMA.to_owned(),
        1..VERSION => MIGRATIONS[usize::try_from(version - 1).unwrap_or(0)..].concat(),
        _ => return Ok(()),
    };
    connection
        .execute_batch(&format!(
            "BEGIN; {steps} PRAGMA user_version = {VERSION}; COMMIT;"
        ))
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use std::{env, os::unix::fs::PermissionsExt};

    use super::*;

    const SESSION: &str = "0b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
    const OTHER_SESSION: &str = "9e8d7c6b-5a49-4382-a170-6f5e4d3c2b1a";

    fn scratch(case: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("rappel-store-{}-{case}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn tab(name: Option<&str>, directory: Option<&str>) -> SavedTab {
        SavedTab {
            id: TabId::new(),
            name: name.map(str::to_owned),
            directory: directory.map(PathBuf::from),
            claude_session: None,
            resume: None,
        }
    }

    // Exercises a store that does not exist yet.
    // Simulates the first start of rappel, without the directory of its
    // state.
    #[test]
    fn makes_a_private_store_with_no_tabs() {
        let dir = scratch("new");
        let path = dir.join("rappel/rappel.db");
        // The store starts empty.
        let store = Store::open(&path).unwrap();
        assert_eq!(store.session().unwrap(), Session::default());
        // Only the user can read the store and enter its directory.
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the tabs that the store keeps.
    // Simulates tabs saved, then saved again after a tab closed, another
    // opened, two moved, a name changed, a Claude Code session ended and
    // another started, and the active tab changed, and read back after
    // rappel started again.
    #[test]
    fn keeps_the_tabs_in_their_places() {
        let dir = scratch("tabs");
        let path = dir.join("rappel.db");
        let mut store = Store::open(&path).unwrap();
        // Three tabs, the second named, active and running Claude Code,
        // the third with a directory that is not UTF-8.
        let odd = PathBuf::from(OsStr::from_bytes(b"/tmp/\xff"));
        let first = tab(None, Some("/home"));
        let mut second = tab(Some("logs \"x\""), Some("/var/log"));
        second.claude_session = Some(SESSION.to_owned());
        let mut third = tab(None, None);
        third.directory = Some(odd);
        let saved = Session {
            tabs: vec![first.clone(), second.clone(), third.clone()],
            active: Some(second.id),
        };
        store.save(&saved).unwrap();
        assert_eq!(store.session().unwrap(), saved);
        // The first tab closes, a fourth opens before the third and runs
        // Claude Code, the third loses its directory and the second its
        // name and its session, and the fourth is active.
        let mut fourth = tab(Some("build"), Some("/tmp"));
        fourth.claude_session = Some(OTHER_SESSION.to_owned());
        second.name = None;
        second.claude_session = None;
        third.directory = None;
        let changed = Session {
            tabs: vec![second, fourth.clone(), third],
            active: Some(fourth.id),
        };
        store.save(&changed).unwrap();
        drop(store);
        // A new start reads them back as they were last saved.
        let store = Store::open(&path).unwrap();
        assert_eq!(store.session().unwrap(), changed);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the active tab of a session.
    // Simulates a session saved without an active tab, one whose active tab
    // is not among its tabs, and a second tab flagged active from outside.
    #[test]
    fn reads_an_active_tab_only_among_the_tabs() {
        let dir = scratch("active");
        let path = dir.join("rappel.db");
        let mut store = Store::open(&path).unwrap();
        let (one, two) = (tab(None, None), tab(None, None));
        let tabs = vec![one.clone(), two.clone()];
        // A session without an active tab reads back without one.
        let session = |active| Session {
            tabs: tabs.clone(),
            active,
        };
        store.save(&session(None)).unwrap();
        assert_eq!(store.session().unwrap().active, None);
        // An active tab that is not among the tabs reads as none.
        store.save(&session(Some(TabId::new()))).unwrap();
        assert_eq!(store.session().unwrap().active, None);
        // The flag moves from one tab to the other, both ways, also to a
        // tab whose row comes before the flagged one.
        for active in [one.id, two.id, one.id] {
            store.save(&session(Some(active))).unwrap();
            assert_eq!(store.session().unwrap().active, Some(active));
        }
        // Only one tab can carry the flag, as the index of the schema keeps
        // it: flagging a second one from outside breaks a constraint.
        let connection = Connection::open(&path).unwrap();
        let flagged = connection.execute(
            "UPDATE tabs SET active = 1 WHERE id = ?1",
            [&two.id.to_bytes()[..]],
        );
        let code = flagged.err().and_then(|error| error.sqlite_error_code());
        assert_eq!(code, Some(ErrorCode::ConstraintViolation));
        assert_eq!(store.session().unwrap().active, Some(one.id));
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a store that is not a database.
    // Simulates a file that something else wrote at the path of the store.
    #[test]
    fn keeps_a_broken_store_aside() {
        let dir = scratch("broken");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rappel.db");
        // Write a file that is not a database where the store goes.
        fs::write(&path, b"not a database, longer than the header of one").unwrap();
        // The broken file moves aside, and a new store starts empty.
        let store = Store::open(&path).unwrap();
        assert_eq!(store.session().unwrap(), Session::default());
        let kept = fs::read(dir.join("rappel.db.bak")).unwrap();
        assert!(kept.starts_with(b"not a database"));
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a store that is broken below its header.
    // Simulates a store whose first table page was overwritten, as a copy
    // cut short or a failing disk leaves it.
    #[test]
    fn keeps_a_store_with_broken_pages_aside() {
        let dir = scratch("pages");
        let path = dir.join("rappel.db");
        // Save a tab, which the closed store holds in its file.
        let mut store = Store::open(&path).unwrap();
        let session = Session {
            tabs: vec![tab(Some("kept"), None)],
            active: None,
        };
        store.save(&session).unwrap();
        drop(store);
        // Overwrite the second page, the first one of a table.
        let mut bytes = fs::read(&path).unwrap();
        assert!(bytes.len() >= 3 * 4096);
        bytes[4096..2 * 4096].fill(0x5a);
        fs::write(&path, bytes).unwrap();
        // The check at open finds it, the file moves aside, and a new store
        // starts empty.
        let store = Store::open(&path).unwrap();
        assert_eq!(store.session().unwrap(), Session::default());
        assert!(dir.join("rappel.db.bak").exists());
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a row whose id is not one that rappel writes.
    // Simulates a row that another program put in the store with an id of
    // two bytes.
    #[test]
    fn leaves_out_a_tab_with_a_wrong_id() {
        let dir = scratch("id");
        let path = dir.join("rappel.db");
        let mut store = Store::open(&path).unwrap();
        // Put in the row through a connection of its own.
        let connection = Connection::open(&path).unwrap();
        connection
            .execute(
                "INSERT INTO tabs (id, place) VALUES (?1, 0)",
                [&[1u8, 2][..]],
            )
            .unwrap();
        // Reading leaves it out.
        assert_eq!(store.session().unwrap(), Session::default());
        // The next save removes it, as a tab that is gone.
        let session = Session {
            tabs: vec![tab(None, None)],
            active: None,
        };
        store.save(&session).unwrap();
        let rows: i64 = connection
            .query_row("SELECT count(*) FROM tabs", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        assert_eq!(store.session().unwrap(), session);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a store of the first schema version.
    // Simulates a store that an older rappel wrote, with an active named
    // tab, opened by a rappel that keeps the Claude Code session of each
    // tab.
    #[test]
    fn moves_a_store_of_version_1_to_this_version() {
        let dir = scratch("version-1");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rappel.db");
        // Write the schema of version 1 and a tab, as an older rappel did.
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE tabs (
                     id BLOB PRIMARY KEY NOT NULL,
                     place INTEGER NOT NULL,
                     name TEXT,
                     directory BLOB,
                     active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1))
                 ) STRICT;
                 CREATE UNIQUE INDEX one_active ON tabs (active) WHERE active;
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        let id = TabId::new();
        connection
            .execute(
                "INSERT INTO tabs (id, place, name, active) VALUES (?1, 0, 'logs', 1)",
                [&id.to_bytes()[..]],
            )
            .unwrap();
        drop(connection);
        // Opening it keeps the tab, without a session, and moves the store
        // to the version of this schema.
        let mut store = Store::open(&path).unwrap();
        let kept = SavedTab {
            id,
            name: Some("logs".to_owned()),
            directory: None,
            claude_session: None,
            resume: None,
        };
        let session = store.session().unwrap();
        assert_eq!(session.tabs, std::slice::from_ref(&kept));
        assert_eq!(session.active, Some(id));
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
        // The tab can keep a session now.
        let session = Session {
            tabs: vec![SavedTab {
                claude_session: Some(SESSION.to_owned()),
                ..kept
            }],
            active: Some(id),
        };
        store.save(&session).unwrap();
        assert_eq!(store.session().unwrap(), session);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the resume command of a tab.
    // Simulates a program that reported its command with an empty argument,
    // in a directory that is not UTF-8, a second one without a directory,
    // and a command that holds a newline, which rappel never keeps.
    #[test]
    fn keeps_the_resume_command_of_a_tab() {
        let dir = scratch("resume");
        let path = dir.join("rappel.db");
        let mut store = Store::open(&path).unwrap();
        let command =
            |elements: &[&str]| elements.iter().map(|&element| element.to_owned()).collect();
        // A command with an empty last argument, from the report, and one
        // without a directory.
        let mut first = tab(None, Some("/home"));
        first.resume = Some(Resume {
            command: command(&["nvim", "-S", ""]),
            directory: Some(PathBuf::from(OsStr::from_bytes(b"/tmp/\xff"))),
            reported: true,
            user: 1000,
        });
        let mut second = tab(None, None);
        second.resume = Some(Resume {
            command: command(&["/usr/bin/copilot", "--resume"]),
            directory: None,
            reported: false,
            user: 1001,
        });
        let saved = Session {
            tabs: vec![first.clone(), second.clone()],
            active: None,
        };
        store.save(&saved).unwrap();
        // Both read back as they were saved.
        assert_eq!(store.session().unwrap(), saved);
        // A command with a newline in an argument is kept as none, and a
        // tab without a command loses the one it had.
        first.resume = Some(Resume {
            command: command(&["sh", "a\nb"]),
            directory: None,
            reported: false,
            user: 1000,
        });
        second.resume = None;
        store
            .save(&Session {
                tabs: vec![first.clone(), second.clone()],
                active: None,
            })
            .unwrap();
        let read = store.session().unwrap();
        assert_eq!(read.tabs[0].resume, None);
        assert_eq!(read.tabs[1].resume, None);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a store of the second schema version.
    // Simulates a store that a rappel without program resume wrote, with a
    // tab that ran Claude Code, opened by a rappel that keeps the resume
    // command of each tab.
    #[test]
    fn moves_a_store_of_version_2_to_this_version() {
        let dir = scratch("version-2");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rappel.db");
        // Write the schema of version 2 and a tab, as an older rappel did.
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE tabs (
                     id BLOB PRIMARY KEY NOT NULL,
                     place INTEGER NOT NULL,
                     name TEXT,
                     directory BLOB,
                     active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1)),
                     claude_session TEXT
                 ) STRICT;
                 CREATE UNIQUE INDEX one_active ON tabs (active) WHERE active;
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        let id = TabId::new();
        connection
            .execute(
                "INSERT INTO tabs (id, place, claude_session) VALUES (?1, 0, ?2)",
                params![&id.to_bytes()[..], SESSION],
            )
            .unwrap();
        drop(connection);
        // Opening it keeps the tab and its session, without a resume
        // command, and moves the store to the version of this schema.
        let mut store = Store::open(&path).unwrap();
        let kept = SavedTab {
            id,
            name: None,
            directory: None,
            claude_session: Some(SESSION.to_owned()),
            resume: None,
        };
        assert_eq!(store.session().unwrap().tabs, std::slice::from_ref(&kept));
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
        // The tab can keep a resume command now.
        let session = Session {
            tabs: vec![SavedTab {
                resume: Some(Resume {
                    command: vec!["lazygit".to_owned()],
                    directory: Some(PathBuf::from("/home/user/src")),
                    reported: true,
                    user: 1000,
                }),
                ..kept
            }],
            active: None,
        };
        store.save(&session).unwrap();
        assert_eq!(store.session().unwrap(), session);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a store that a newer rappel made.
    // Simulates a schema version above the one this rappel knows.
    #[test]
    fn leaves_a_newer_store_alone() {
        let dir = scratch("newer");
        let path = dir.join("rappel.db");
        // Make a store, and give it the version of a newer schema.
        drop(Store::open(&path).unwrap());
        let version = |path: &Path| -> i64 {
            Connection::open(path)
                .unwrap()
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap()
        };
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "user_version", VERSION + 1)
            .unwrap();
        drop(connection);
        // Opening it fails, the file keeps its version and its place, and no
        // copy moves aside.
        let opened = Store::open(&path);
        assert_eq!(opened.err().map(|error| error.kind()), Some(NEWER_STORE));
        assert_eq!(version(&path), VERSION + 1);
        assert!(!dir.join("rappel.db.bak").exists());
        let _ = fs::remove_dir_all(dir);
    }
}
