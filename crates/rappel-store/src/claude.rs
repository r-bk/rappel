use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::Path,
    time::Duration,
};

use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, params};

use crate::{
    Error,
    errors::kind::*,
    store::{beside, create},
};

const VERSION: i64 = 1;
const SCHEMA: &str = "
    DROP TABLE IF EXISTS subagents;
    DROP TABLE IF EXISTS limits;
    CREATE TABLE subagents (
        session TEXT NOT NULL,
        agent TEXT NOT NULL,
        PRIMARY KEY (session, agent)
    ) STRICT, WITHOUT ROWID;
    CREATE TABLE limits (
        name TEXT PRIMARY KEY NOT NULL,
        used REAL NOT NULL,
        resets_at INTEGER NOT NULL
    ) STRICT;
";
const WAIT: Duration = Duration::from_secs(1);
pub(crate) const JOURNAL: &str = "-journal";
const FIVE_HOUR: &str = "five_hour";
const SEVEN_DAY: &str = "seven_day";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClaudeWindow {
    pub used: f64,
    pub resets_at: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClaudeLimits {
    pub five_hour: Option<ClaudeWindow>,
    pub seven_day: Option<ClaudeWindow>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClaudeReading {
    pub subagents: BTreeMap<String, usize>,
    pub limits: ClaudeLimits,
}

pub struct ClaudeStore {
    connection: Connection,
}

impl ClaudeStore {
    pub fn open(path: &Path) -> Result<ClaudeStore, Error> {
        match open(path) {
            Err(Opening::Broken(error)) => {
                tracing::warn!(
                    path = %path.display(),
                    %error,
                    "the store of Claude Code is not a database rappel can read, so rappel starts a new one"
                );
                ClaudeStore::remove(path).map_err(|error| {
                    tracing::warn!(path = %path.display(), %error, "cannot remove the broken store of Claude Code");
                    OPEN_FAILED
                })?;
                open(path).map_err(Opening::into_error)
            }
            opened => opened.map_err(Opening::into_error),
        }
    }

    pub fn remove(path: &Path) -> io::Result<()> {
        for path in [path.to_path_buf(), beside(path, JOURNAL)] {
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn start(&mut self, session: &str, agent: &str) -> Result<(), Error> {
        self.write(
            "INSERT OR IGNORE INTO subagents (session, agent) VALUES (?1, ?2)",
            [session, agent],
        )
    }

    pub fn stop(&mut self, session: &str, agent: &str) -> Result<(), Error> {
        self.write(
            "DELETE FROM subagents WHERE session = ?1 AND agent = ?2",
            [session, agent],
        )
    }

    pub fn end(&mut self, session: &str) -> Result<(), Error> {
        self.write("DELETE FROM subagents WHERE session = ?1", [session])
    }

    pub fn keep(&mut self, sessions: &[&str]) -> Result<(), Error> {
        let kept: HashSet<&str> = sessions.iter().copied().collect();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(write)?;
        let stored: Vec<String> = transaction
            .prepare("SELECT DISTINCT session FROM subagents")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get(0))?
                    .collect::<Result<_, _>>()
            })
            .map_err(write)?;
        for session in stored {
            if !kept.contains(session.as_str()) {
                transaction
                    .execute("DELETE FROM subagents WHERE session = ?1", [&session])
                    .map_err(write)?;
            }
        }
        transaction.commit().map_err(write)
    }

    pub fn set_limits(&mut self, limits: ClaudeLimits) -> Result<(), Error> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(write)?;
        transaction
            .execute("DELETE FROM limits", [])
            .map_err(write)?;
        for (name, window) in [(FIVE_HOUR, limits.five_hour), (SEVEN_DAY, limits.seven_day)] {
            if let Some(window) = window {
                transaction
                    .execute(
                        "INSERT INTO limits (name, used, resets_at) VALUES (?1, ?2, ?3)",
                        params![
                            name,
                            window.used,
                            i64::try_from(window.resets_at).unwrap_or(i64::MAX)
                        ],
                    )
                    .map_err(write)?;
            }
        }
        transaction.commit().map_err(write)
    }

    pub fn read(&self) -> Result<ClaudeReading, Error> {
        let read = |error: rusqlite::Error| {
            tracing::warn!(%error, "cannot read the store of Claude Code");
            READ_FAILED
        };
        let transaction = self.connection.unchecked_transaction().map_err(read)?;
        let subagents = transaction
            .prepare("SELECT session, count(*) FROM subagents GROUP BY session")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| {
                        let count: i64 = row.get(1)?;
                        Ok((row.get(0)?, usize::try_from(count).unwrap_or(0)))
                    })?
                    .collect::<Result<_, _>>()
            })
            .map_err(read)?;
        let window = |name: &str| {
            transaction
                .query_row(
                    "SELECT used, resets_at FROM limits WHERE name = ?1",
                    [name],
                    |row| Ok((row.get::<_, f64>(0)?, row.get::<_, i64>(1)?)),
                )
                .optional()
                .map(|window| {
                    window.map(|(used, resets_at)| ClaudeWindow {
                        used,
                        resets_at: u64::try_from(resets_at).unwrap_or(0),
                    })
                })
                .map_err(read)
        };
        let limits = ClaudeLimits {
            five_hour: window(FIVE_HOUR)?,
            seven_day: window(SEVEN_DAY)?,
        };
        Ok(ClaudeReading { subagents, limits })
    }

    fn write<const N: usize>(&mut self, sql: &str, values: [&str; N]) -> Result<(), Error> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(write)?;
        transaction
            .execute(sql, rusqlite::params_from_iter(values))
            .map_err(write)?;
        transaction.commit().map_err(write)
    }
}

fn write(error: rusqlite::Error) -> Error {
    tracing::warn!(%error, "cannot write the store of Claude Code");
    WRITE_FAILED.into()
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
                tracing::warn!(%error, "the new store of Claude Code cannot be read either");
                OPEN_FAILED.into()
            }
        }
    }
}

fn open(path: &Path) -> Result<ClaudeStore, Opening> {
    create(path).map_err(|error| {
        tracing::warn!(path = %path.display(), %error, "cannot make the store of Claude Code");
        Opening::Failed(OPEN_FAILED.into())
    })?;
    let mut connection = Connection::open(path).map_err(|error| {
        tracing::warn!(path = %path.display(), %error, "cannot open the store of Claude Code");
        Opening::Failed(OPEN_FAILED.into())
    })?;
    set_up(&mut connection)?;
    Ok(ClaudeStore { connection })
}

fn set_up(connection: &mut Connection) -> Result<(), Opening> {
    let failed = |error: rusqlite::Error| match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => {
            Opening::Broken(error.to_string())
        }
        _ => {
            tracing::warn!(%error, "cannot set up the store of Claude Code");
            Opening::Failed(OPEN_FAILED.into())
        }
    };
    connection.busy_timeout(WAIT).map_err(failed)?;
    connection
        .pragma_update(None, "synchronous", "off")
        .map_err(failed)?;
    let check: String = connection
        .pragma_query_value(None, "quick_check", |row| row.get(0))
        .map_err(failed)?;
    if check != "ok" {
        return Err(Opening::Broken(check));
    }
    let version = |connection: &Connection| {
        connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .map_err(failed)
    };
    if version(connection)? == VERSION {
        return Ok(());
    }
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)?;
    let found = version(&transaction)?;
    if found > VERSION {
        tracing::warn!(
            version = found,
            "the store of Claude Code comes from a newer rappel, so rappel leaves it alone"
        );
        return Err(Opening::Failed(NEWER_STORE.into()));
    }
    if found < VERSION {
        transaction
            .execute_batch(&format!("{SCHEMA} PRAGMA user_version = {VERSION};"))
            .map_err(failed)?;
    }
    transaction.commit().map_err(failed)
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        os::unix::fs::PermissionsExt,
        path::PathBuf,
        thread,
        time::{Duration, Instant},
    };

    use super::*;

    const SESSION: &str = "0b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
    const OTHER_SESSION: &str = "9e8d7c6b-5a49-4382-a170-6f5e4d3c2b1a";

    fn scratch(case: &str) -> PathBuf {
        let dir =
            env::temp_dir().join(format!("rappel-store-claude-{}-{case}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn counts(store: &ClaudeStore) -> Vec<(String, usize)> {
        store.read().unwrap().subagents.into_iter().collect()
    }

    // Exercises a store of Claude Code that does not exist yet.
    // Simulates the first report of a hook, without the directory of
    // rappel in the runtime directory.
    #[test]
    fn makes_a_private_store_of_one_file() {
        let dir = scratch("new");
        let path = dir.join("rappel/claude.db");
        // The store starts empty.
        let mut store = ClaudeStore::open(&path).unwrap();
        assert_eq!(store.read().unwrap(), ClaudeReading::default());
        // Only the user can read the store and enter its directory.
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        // A write leaves the database alone in its directory, without a
        // journal or the files of WAL.
        store.start(SESSION, "a1").unwrap();
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["claude.db"]);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the subagents that the store counts.
    // Simulates subagents of two sessions that start, start again as a
    // resumed subagent does, stop, stop without a start, and end with
    // their session, and a pruning to the sessions that still run.
    #[test]
    fn counts_the_subagents_of_each_session() {
        let dir = scratch("subagents");
        let path = dir.join("claude.db");
        let mut store = ClaudeStore::open(&path).unwrap();
        // Two subagents of one session and one of another, the first
        // started twice.
        store.start(SESSION, "a1").unwrap();
        store.start(SESSION, "a2").unwrap();
        store.start(SESSION, "a1").unwrap();
        store.start(OTHER_SESSION, "b1").unwrap();
        assert_eq!(
            counts(&store),
            [(SESSION.to_owned(), 2), (OTHER_SESSION.to_owned(), 1)]
        );
        // A stop removes its subagent, and one without a start changes
        // nothing.
        store.stop(SESSION, "a1").unwrap();
        store.stop(SESSION, "a9").unwrap();
        assert_eq!(
            counts(&store),
            [(SESSION.to_owned(), 1), (OTHER_SESSION.to_owned(), 1)]
        );
        // The end of a session removes its subagents.
        store.end(OTHER_SESSION).unwrap();
        assert_eq!(counts(&store), [(SESSION.to_owned(), 1)]);
        // Another process of rappel reads the same counts.
        drop(store);
        let mut store = ClaudeStore::open(&path).unwrap();
        assert_eq!(counts(&store), [(SESSION.to_owned(), 1)]);
        // A pruning keeps the subagents of the sessions that run, and
        // removes the others.
        store.start(OTHER_SESSION, "b2").unwrap();
        store.keep(&[OTHER_SESSION]).unwrap();
        assert_eq!(counts(&store), [(OTHER_SESSION.to_owned(), 1)]);
        store.keep(&[]).unwrap();
        assert_eq!(counts(&store), []);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the limits that the store keeps.
    // Simulates a status line with both windows, then one without the
    // weekly window, as Claude Code drops a window once it resets.
    #[test]
    fn replaces_the_limits() {
        let dir = scratch("limits");
        let path = dir.join("claude.db");
        let mut store = ClaudeStore::open(&path).unwrap();
        // Both windows are kept as they came.
        let five_hour = ClaudeWindow {
            used: 42.5,
            resets_at: 1_765_000_000,
        };
        let seven_day = ClaudeWindow {
            used: 93.0,
            resets_at: 1_765_400_000,
        };
        let both = ClaudeLimits {
            five_hour: Some(five_hour),
            seven_day: Some(seven_day),
        };
        store.set_limits(both).unwrap();
        assert_eq!(store.read().unwrap().limits, both);
        // A report without the weekly window leaves it out.
        let one = ClaudeLimits {
            five_hour: Some(ClaudeWindow {
                used: 50.0,
                ..five_hour
            }),
            seven_day: None,
        };
        store.set_limits(one).unwrap();
        assert_eq!(store.read().unwrap().limits, one);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a write while another process holds the lock.
    // Simulates a hook that reports while another hook writes.
    #[test]
    fn waits_for_the_lock_of_another_writer() {
        let dir = scratch("lock");
        let path = dir.join("claude.db");
        let mut store = ClaudeStore::open(&path).unwrap();
        // Another connection takes the write lock and lets it go after
        // 100 ms.
        let held = path.clone();
        let (taken, wait) = std::sync::mpsc::channel();
        let other = thread::spawn(move || {
            let connection = Connection::open(held).unwrap();
            connection.execute_batch("BEGIN IMMEDIATE").unwrap();
            taken.send(()).unwrap();
            thread::sleep(Duration::from_millis(100));
            connection.execute_batch("COMMIT").unwrap();
        });
        wait.recv().unwrap();
        // The write waits for the lock rather than failing.
        let started = Instant::now();
        store.start(SESSION, "a1").unwrap();
        assert!(started.elapsed() >= Duration::from_millis(50));
        other.join().unwrap();
        assert_eq!(counts(&store), [(SESSION.to_owned(), 1)]);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the removal of the store.
    // Simulates rappel claude uninstall with a store, with a store whose
    // last write left its journal, and without a store.
    #[test]
    fn removes_the_store_and_its_journal() {
        let dir = scratch("remove");
        let path = dir.join("claude.db");
        // The store goes, and so does a journal next to it.
        let mut store = ClaudeStore::open(&path).unwrap();
        store.start(SESSION, "a1").unwrap();
        drop(store);
        fs::write(beside(&path, JOURNAL), b"").unwrap();
        ClaudeStore::remove(&path).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        // Without a store there is nothing to remove.
        ClaudeStore::remove(&path).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a store that rappel cannot use as it is.
    // Simulates a file that is not a database, a database of another
    // shape without a version, and one that a newer rappel wrote.
    #[test]
    fn starts_again_from_a_store_it_cannot_read() {
        let dir = scratch("broken");
        let path = dir.join("claude.db");
        fs::create_dir_all(&dir).unwrap();
        // A file that is not a database is replaced by an empty store.
        fs::write(&path, b"not a database, but long enough to have a header").unwrap();
        let mut store = ClaudeStore::open(&path).unwrap();
        assert_eq!(store.read().unwrap(), ClaudeReading::default());
        store.start(SESSION, "a1").unwrap();
        drop(store);
        // A database without a version gets the schema, its tables
        // gone.
        fs::remove_file(&path).unwrap();
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch("CREATE TABLE subagents (id INTEGER)")
            .unwrap();
        drop(connection);
        let mut store = ClaudeStore::open(&path).unwrap();
        store.start(SESSION, "a1").unwrap();
        assert_eq!(counts(&store), [(SESSION.to_owned(), 1)]);
        drop(store);
        // A database of a newer rappel is left alone.
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "user_version", VERSION + 1)
            .unwrap();
        drop(connection);
        let error = ClaudeStore::open(&path).err().unwrap();
        assert_eq!(error.kind(), NEWER_STORE);
        let connection = Connection::open(&path).unwrap();
        let rows: i64 = connection
            .query_row("SELECT count(*) FROM subagents", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        let _ = fs::remove_dir_all(dir);
    }
}
