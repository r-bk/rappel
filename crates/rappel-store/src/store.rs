use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    fs::{self, DirBuilder, OpenOptions},
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

use rusqlite::{Connection, ErrorCode, Row, params};

use crate::{Error, TabId, claude::JOURNAL, errors::kind::*};

const VERSION: i64 = 4;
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
        resume_user INTEGER,
        focused INTEGER
    ) STRICT;
    CREATE UNIQUE INDEX one_active ON tabs (active) WHERE active;
    CREATE TABLE panes (
        tab BLOB NOT NULL,
        place INTEGER NOT NULL,
        directory BLOB,
        claude_session TEXT,
        resume_command TEXT,
        resume_directory BLOB,
        resume_reported INTEGER,
        resume_user INTEGER,
        PRIMARY KEY (tab, place)
    ) STRICT;
    CREATE TABLE splits (
        tab BLOB NOT NULL,
        node INTEGER NOT NULL,
        direction TEXT NOT NULL CHECK (direction IN ('right', 'down')),
        share REAL NOT NULL CHECK (share >= 0 AND share <= 1),
        first_split INTEGER,
        first_pane INTEGER,
        second_split INTEGER,
        second_pane INTEGER,
        CHECK ((first_split IS NULL) != (first_pane IS NULL)),
        CHECK ((second_split IS NULL) != (second_pane IS NULL)),
        PRIMARY KEY (tab, node)
    ) STRICT;
";
const MIGRATIONS: [&str; 3] = [
    "ALTER TABLE tabs ADD COLUMN claude_session TEXT;",
    "ALTER TABLE tabs ADD COLUMN resume_command TEXT;
     ALTER TABLE tabs ADD COLUMN resume_directory BLOB;
     ALTER TABLE tabs ADD COLUMN resume_reported INTEGER;
     ALTER TABLE tabs ADD COLUMN resume_user INTEGER;",
    "ALTER TABLE tabs ADD COLUMN focused INTEGER;
     CREATE TABLE panes (
         tab BLOB NOT NULL,
         place INTEGER NOT NULL,
         directory BLOB,
         claude_session TEXT,
         resume_command TEXT,
         resume_directory BLOB,
         resume_reported INTEGER,
         resume_user INTEGER,
         PRIMARY KEY (tab, place)
     ) STRICT;
     CREATE TABLE splits (
         tab BLOB NOT NULL,
         node INTEGER NOT NULL,
         direction TEXT NOT NULL CHECK (direction IN ('right', 'down')),
         share REAL NOT NULL CHECK (share >= 0 AND share <= 1),
         first_split INTEGER,
         first_pane INTEGER,
         second_split INTEGER,
         second_pane INTEGER,
         CHECK ((first_split IS NULL) != (first_pane IS NULL)),
         CHECK ((second_split IS NULL) != (second_pane IS NULL)),
         PRIMARY KEY (tab, node)
     ) STRICT;",
];
const SEPARATOR: &str = "\n";
const RIGHT: &str = "right";
const DOWN: &str = "down";
const BACKUP: &str = ".bak";
const WAL: &str = "-wal";
const SHARED: &str = "-shm";

#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub id: TabId,
    pub name: Option<String>,
    pub panes: Vec<SavedPane>,
    pub layout: SavedLayout,
    pub focused: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedPane {
    pub directory: Option<PathBuf>,
    pub claude_session: Option<String>,
    pub resume: Option<Resume>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SavedLayout {
    Pane(usize),
    Split {
        direction: SavedDirection,
        share: f64,
        first: Box<SavedLayout>,
        second: Box<SavedLayout>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedDirection {
    Right,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Split(i64),
    Pane(i64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SplitRow {
    direction: Option<SavedDirection>,
    share: f64,
    first: Option<Side>,
    second: Option<Side>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    pub command: Vec<String>,
    pub directory: Option<PathBuf>,
    pub reported: bool,
    pub user: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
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
        let mut panes = self.panes().map_err(read)?;
        let mut splits = self.splits().map_err(read)?;
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, name, active, focused, directory, claude_session,
                     resume_command, resume_directory, resume_reported, resume_user
                 FROM tabs ORDER BY place",
            )
            .map_err(read)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, Vec<u8>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, bool>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    read_pane(row, 4)?,
                ))
            })
            .map_err(read)?;
        let mut tabs = Vec::new();
        let mut active = None;
        for row in rows {
            let (id, name, flagged, focused, first) = row.map_err(read)?;
            let mut kept = vec![first];
            kept.extend(panes.remove(&id).unwrap_or_default());
            let layout = splits.remove(&id).unwrap_or_default();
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
            let (layout, focused) =
                read_layout(layout, focused, kept.len()).unwrap_or_else(|| {
                    tracing::warn!(
                        "the store holds a tab whose splits do not join each of its panes once, so rappel keeps its first pane only"
                    );
                    kept.truncate(1);
                    (SavedLayout::Pane(0), 0)
                });
            tabs.push(SavedTab {
                id,
                name,
                panes: kept,
                layout,
                focused,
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
        transaction
            .execute("DELETE FROM panes", [])
            .map_err(write)?;
        transaction
            .execute("DELETE FROM splits", [])
            .map_err(write)?;
        for (place, tab) in session.tabs.iter().enumerate() {
            let (directory, claude_session, command, resume_directory, reported, user) =
                tab.panes.first().map(pane_columns).unwrap_or_default();
            let split = tab.panes.len() > 1;
            transaction
                .execute(
                    "INSERT INTO tabs (id, place, name, directory, active, claude_session,
                         resume_command, resume_directory, resume_reported, resume_user,
                         focused)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT (id) DO UPDATE SET
                         place = excluded.place,
                         name = excluded.name,
                         directory = excluded.directory,
                         active = excluded.active,
                         claude_session = excluded.claude_session,
                         resume_command = excluded.resume_command,
                         resume_directory = excluded.resume_directory,
                         resume_reported = excluded.resume_reported,
                         resume_user = excluded.resume_user,
                         focused = excluded.focused",
                    params![
                        tab.id.to_bytes(),
                        number(place),
                        tab.name,
                        directory,
                        session.active == Some(tab.id),
                        claude_session,
                        command,
                        resume_directory,
                        reported,
                        user,
                        split.then(|| number(tab.focused)),
                    ],
                )
                .map_err(write)?;
            if split {
                save_splits(&transaction, &tab.id.to_bytes(), &tab.layout, &mut 0)
                    .map_err(write)?;
            }
            for (place, pane) in tab.panes.iter().enumerate().skip(1) {
                let (directory, claude_session, command, resume_directory, reported, user) =
                    pane_columns(pane);
                transaction
                    .execute(
                        "INSERT INTO panes (tab, place, directory, claude_session,
                             resume_command, resume_directory, resume_reported, resume_user)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            tab.id.to_bytes(),
                            number(place),
                            directory,
                            claude_session,
                            command,
                            resume_directory,
                            reported,
                            user,
                        ],
                    )
                    .map_err(write)?;
            }
        }
        transaction.commit().map_err(write)?;
        Ok(())
    }

    fn panes(&self) -> rusqlite::Result<HashMap<Vec<u8>, Vec<SavedPane>>> {
        let mut statement = self.connection.prepare(
            "SELECT tab, directory, claude_session,
                 resume_command, resume_directory, resume_reported, resume_user
             FROM panes ORDER BY tab, place",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, Vec<u8>>(0)?, read_pane(row, 1)?))
        })?;
        let mut panes: HashMap<Vec<u8>, Vec<SavedPane>> = HashMap::new();
        for row in rows {
            let (tab, pane) = row?;
            panes.entry(tab).or_default().push(pane);
        }
        Ok(panes)
    }

    fn splits(&self) -> rusqlite::Result<HashMap<Vec<u8>, HashMap<i64, SplitRow>>> {
        let mut statement = self.connection.prepare(
            "SELECT tab, node, direction, share, first_split, first_pane, second_split,
                 second_pane
             FROM splits",
        )?;
        let rows = statement.query_map([], |row| {
            let split = SplitRow {
                direction: read_direction(&row.get::<_, String>(2)?),
                share: row.get(3)?,
                first: read_side(row.get(4)?, row.get(5)?),
                second: read_side(row.get(6)?, row.get(7)?),
            };
            Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, i64>(1)?, split))
        })?;
        let mut splits: HashMap<Vec<u8>, HashMap<i64, SplitRow>> = HashMap::new();
        for row in rows {
            let (tab, node, split) = row?;
            splits.entry(tab).or_default().insert(node, split);
        }
        Ok(splits)
    }
}

fn path(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(&bytes))
}

fn bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

fn number(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn storable(command: &[String]) -> bool {
    !command.is_empty() && command.iter().all(|element| !element.contains(SEPARATOR))
}

type PaneColumns<'a> = (
    Option<&'a [u8]>,
    Option<&'a str>,
    Option<String>,
    Option<&'a [u8]>,
    Option<bool>,
    Option<u32>,
);

fn pane_columns(pane: &SavedPane) -> PaneColumns<'_> {
    let resume = pane
        .resume
        .as_ref()
        .filter(|resume| storable(&resume.command));
    (
        pane.directory.as_deref().map(bytes),
        pane.claude_session.as_deref(),
        resume.map(|resume| resume.command.join(SEPARATOR)),
        resume.and_then(|resume| resume.directory.as_deref().map(bytes)),
        resume.map(|resume| resume.reported),
        resume.map(|resume| resume.user),
    )
}

fn read_pane(row: &Row, from: usize) -> rusqlite::Result<SavedPane> {
    Ok(SavedPane {
        directory: row.get::<_, Option<Vec<u8>>>(from)?.map(path),
        claude_session: row.get(from + 1)?,
        resume: read_resume((
            row.get(from + 2)?,
            row.get(from + 3)?,
            row.get(from + 4)?,
            row.get(from + 5)?,
        )),
    })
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

fn save_splits(
    connection: &Connection,
    tab: &[u8],
    layout: &SavedLayout,
    nodes: &mut i64,
) -> rusqlite::Result<Side> {
    let (direction, share, first, second) = match layout {
        SavedLayout::Pane(at) => return Ok(Side::Pane(number(*at))),
        SavedLayout::Split {
            direction,
            share,
            first,
            second,
        } => (direction, share, first, second),
    };
    let node = *nodes;
    *nodes += 1;
    let (first_split, first_pane) = side_columns(save_splits(connection, tab, first, nodes)?);
    let (second_split, second_pane) = side_columns(save_splits(connection, tab, second, nodes)?);
    let direction = match direction {
        SavedDirection::Right => RIGHT,
        SavedDirection::Down => DOWN,
    };
    connection.execute(
        "INSERT INTO splits (tab, node, direction, share, first_split, first_pane,
             second_split, second_pane)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            tab,
            node,
            direction,
            share,
            first_split,
            first_pane,
            second_split,
            second_pane,
        ],
    )?;
    Ok(Side::Split(node))
}

fn side_columns(side: Side) -> (Option<i64>, Option<i64>) {
    match side {
        Side::Split(node) => (Some(node), None),
        Side::Pane(place) => (None, Some(place)),
    }
}

fn read_side(split: Option<i64>, pane: Option<i64>) -> Option<Side> {
    match (split, pane) {
        (Some(node), None) => Some(Side::Split(node)),
        (None, Some(place)) => Some(Side::Pane(place)),
        _ => None,
    }
}

fn read_direction(text: &str) -> Option<SavedDirection> {
    match text {
        RIGHT => Some(SavedDirection::Right),
        DOWN => Some(SavedDirection::Down),
        _ => None,
    }
}

fn read_layout(
    mut splits: HashMap<i64, SplitRow>,
    focused: Option<i64>,
    count: usize,
) -> Option<(SavedLayout, usize)> {
    if splits.len() + 1 != count {
        return None;
    }
    let root = if splits.is_empty() {
        Side::Pane(0)
    } else {
        Side::Split(0)
    };
    let mut seen = vec![false; count];
    let layout = join(root, &mut splits, &mut seen)?;
    if !splits.is_empty() || seen.contains(&false) {
        return None;
    }
    let focused = focused.and_then(|focused| usize::try_from(focused).ok());
    Some((
        layout,
        focused.filter(|&focused| focused < count).unwrap_or(0),
    ))
}

fn join(side: Side, splits: &mut HashMap<i64, SplitRow>, seen: &mut [bool]) -> Option<SavedLayout> {
    match side {
        Side::Pane(place) => {
            let at = usize::try_from(place).ok()?;
            let seen = seen.get_mut(at).filter(|seen| !**seen)?;
            *seen = true;
            Some(SavedLayout::Pane(at))
        }
        Side::Split(node) => {
            let split = splits.remove(&node)?;
            Some(SavedLayout::Split {
                direction: split.direction?,
                share: split.share,
                first: Box::new(join(split.first?, splits, seen)?),
                second: Box::new(join(split.second?, splits, seen)?),
            })
        }
    }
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

pub fn files(path: &Path) -> [PathBuf; 5] {
    ["", JOURNAL, WAL, SHARED, BACKUP].map(|suffix| beside(path, suffix))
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
            panes: vec![pane(directory)],
            layout: SavedLayout::Pane(0),
            focused: 0,
        }
    }

    fn pane(directory: Option<&str>) -> SavedPane {
        SavedPane {
            directory: directory.map(PathBuf::from),
            ..SavedPane::default()
        }
    }

    type SplitColumns = (
        i64,
        String,
        f64,
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Option<i64>,
    );

    fn schema(path: &Path) -> Vec<(String, String, String, bool, i64)> {
        let connection = Connection::open(path).unwrap();
        let mut statement = connection
            .prepare(
                "SELECT m.name, p.name, p.type, p.\"notnull\", p.pk
                 FROM sqlite_schema AS m, pragma_table_info(m.name) AS p
                 WHERE m.type = 'table'
                 ORDER BY m.name, p.name",
            )
            .unwrap();
        statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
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
        second.panes[0].claude_session = Some(SESSION.to_owned());
        let mut third = tab(None, None);
        third.panes[0].directory = Some(odd);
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
        fourth.panes[0].claude_session = Some(OTHER_SESSION.to_owned());
        second.name = None;
        second.panes[0].claude_session = None;
        third.panes[0].directory = None;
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
        // While the new store is open, its directory holds the files that
        // rappel names as those of the store, but for the journal that
        // SQLite keeps only until the store uses a WAL, and no other.
        let journal = beside(&path, JOURNAL);
        let mut named: Vec<PathBuf> = files(&path).into();
        named.retain(|file| *file != journal);
        named.sort();
        let entries = fs::read_dir(&dir).unwrap();
        let mut held: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).collect();
        held.sort();
        assert_eq!(held, named);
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
            panes: vec![SavedPane::default()],
            layout: SavedLayout::Pane(0),
            focused: 0,
        };
        let session = store.session().unwrap();
        assert_eq!(session.tabs, std::slice::from_ref(&kept));
        assert_eq!(session.active, Some(id));
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
        // Each step leaves the tables that a new store has.
        let fresh = dir.join("fresh.db");
        drop(Store::open(&fresh).unwrap());
        assert_eq!(schema(&path), schema(&fresh));
        // The tab can keep a session now.
        let session = Session {
            tabs: vec![SavedTab {
                panes: vec![SavedPane {
                    claude_session: Some(SESSION.to_owned()),
                    ..SavedPane::default()
                }],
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
        first.panes[0].resume = Some(Resume {
            command: command(&["nvim", "-S", ""]),
            directory: Some(PathBuf::from(OsStr::from_bytes(b"/tmp/\xff"))),
            reported: true,
            user: 1000,
        });
        let mut second = tab(None, None);
        second.panes[0].resume = Some(Resume {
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
        first.panes[0].resume = Some(Resume {
            command: command(&["sh", "a\nb"]),
            directory: None,
            reported: false,
            user: 1000,
        });
        second.panes[0].resume = None;
        store
            .save(&Session {
                tabs: vec![first.clone(), second.clone()],
                active: None,
            })
            .unwrap();
        let read = store.session().unwrap();
        assert_eq!(read.tabs[0].panes[0].resume, None);
        assert_eq!(read.tabs[1].panes[0].resume, None);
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
            panes: vec![SavedPane {
                claude_session: Some(SESSION.to_owned()),
                ..SavedPane::default()
            }],
            layout: SavedLayout::Pane(0),
            focused: 0,
        };
        assert_eq!(store.session().unwrap().tabs, std::slice::from_ref(&kept));
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
        // The tab can keep a resume command now.
        let mut resumed = kept;
        resumed.panes[0].resume = Some(Resume {
            command: vec!["lazygit".to_owned()],
            directory: Some(PathBuf::from("/home/user/src")),
            reported: true,
            user: 1000,
        });
        let session = Session {
            tabs: vec![resumed],
            active: None,
        };
        store.save(&session).unwrap();
        assert_eq!(store.session().unwrap(), session);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the panes and the splits of a tab.
    // Simulates a tab split in three, with its focus on the last pane and
    // a program to resume there, beside a tab with one pane, saved again
    // after a pane closed and then after the split tab closed.
    #[test]
    fn keeps_the_panes_and_the_splits_of_a_tab() {
        let dir = scratch("panes");
        let path = dir.join("rappel.db");
        let mut store = Store::open(&path).unwrap();
        // A tab of three panes, the first a third of the width, the other
        // two above each other, and a tab with one pane.
        let split = |direction, share, first, second| SavedLayout::Split {
            direction,
            share,
            first: Box::new(first),
            second: Box::new(second),
        };
        let mut last = pane(Some("/srv"));
        last.claude_session = Some(SESSION.to_owned());
        last.resume = Some(Resume {
            command: vec!["htop".to_owned()],
            directory: None,
            reported: true,
            user: 1000,
        });
        let mut three = tab(Some("work"), Some("/home"));
        three.panes.extend([pane(Some("/tmp")), last]);
        three.layout = split(
            SavedDirection::Right,
            1.0 / 3.0,
            SavedLayout::Pane(0),
            split(
                SavedDirection::Down,
                0.75,
                SavedLayout::Pane(1),
                SavedLayout::Pane(2),
            ),
        );
        three.focused = 2;
        let one = tab(None, Some("/var"));
        let saved = Session {
            tabs: vec![three.clone(), one.clone()],
            active: Some(three.id),
        };
        store.save(&saved).unwrap();
        assert_eq!(store.session().unwrap(), saved);
        // The tab with one pane keeps its row as before the panes, without
        // a focused pane or splits. The split tab keeps its focused pane on
        // its row, and its splits, numbered from the outermost, and its
        // panes past the first take rows of their own.
        let connection = Connection::open(&path).unwrap();
        let focused = |id: TabId| -> Option<i64> {
            connection
                .query_row(
                    "SELECT focused FROM tabs WHERE id = ?1",
                    [&id.to_bytes()[..]],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let splits = |id: TabId| -> Vec<SplitColumns> {
            let mut statement = connection
                .prepare(
                    "SELECT node, direction, share, first_split, first_pane, second_split,
                         second_pane
                     FROM splits WHERE tab = ?1 ORDER BY node",
                )
                .unwrap();
            statement
                .query_map([&id.to_bytes()[..]], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                    ))
                })
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(focused(one.id), None);
        assert_eq!(splits(one.id), []);
        assert_eq!(focused(three.id), Some(2));
        assert_eq!(
            splits(three.id),
            [
                (0, RIGHT.to_owned(), 1.0 / 3.0, None, Some(0), Some(1), None),
                (1, DOWN.to_owned(), 0.75, None, Some(1), None, Some(2)),
            ]
        );
        let rows = |table: &str| -> i64 {
            connection
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
        };
        assert_eq!((rows("panes"), rows("splits")), (2, 2));
        // The middle pane closes, and the last one takes its room.
        three.panes.remove(1);
        three.layout = split(
            SavedDirection::Right,
            1.0 / 3.0,
            SavedLayout::Pane(0),
            SavedLayout::Pane(1),
        );
        three.focused = 1;
        let closed = Session {
            tabs: vec![three.clone(), one.clone()],
            active: Some(three.id),
        };
        store.save(&closed).unwrap();
        assert_eq!(store.session().unwrap(), closed);
        assert_eq!((rows("panes"), rows("splits")), (1, 1));
        // The split tab closes, and its panes and splits go with it.
        let alone = Session {
            tabs: vec![one],
            active: None,
        };
        store.save(&alone).unwrap();
        drop(store);
        assert_eq!(Store::open(&path).unwrap().session().unwrap(), alone);
        assert_eq!((rows("panes"), rows("splits")), (0, 0));
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises the splits that the store reads back.
    // Simulates splits that another program wrote: some join the panes of
    // their tab, some name a pane twice, miss one or name one that is not
    // there, and some miss the outermost split, name one that is not there,
    // run in a circle, leave one out, or hold a side or a direction that
    // rappel never writes.
    #[test]
    fn reads_only_splits_that_join_each_pane_once() {
        let pane = SavedLayout::Pane;
        let (p, s) = (Side::Pane, Side::Split);
        let split = |direction, first, second| SplitRow {
            direction: Some(direction),
            share: 0.5,
            first: Some(first),
            second: Some(second),
        };
        let right = |first, second| split(SavedDirection::Right, first, second);
        let down = |first, second| split(SavedDirection::Down, first, second);
        let rows = |splits: &[(i64, SplitRow)]| splits.iter().copied().collect::<HashMap<_, _>>();
        // No splits fit a tab with one pane only.
        assert_eq!(read_layout(rows(&[]), None, 1), Some((pane(0), 0)));
        assert_eq!(read_layout(rows(&[]), None, 2), None);
        // Splits that join each pane once, with the focus on a pane of the
        // tab or, when it is not one, on the first.
        let joined = SavedLayout::Split {
            direction: SavedDirection::Right,
            share: 0.5,
            first: Box::new(pane(1)),
            second: Box::new(pane(0)),
        };
        let one = rows(&[(0, right(p(1), p(0)))]);
        assert_eq!(
            read_layout(one.clone(), Some(1), 2),
            Some((joined.clone(), 1))
        );
        for focused in [None, Some(2), Some(-1)] {
            assert_eq!(
                read_layout(one.clone(), focused, 2),
                Some((joined.clone(), 0))
            );
        }
        // Nested splits, under any numbers past the outermost.
        let nested = rows(&[(0, right(p(0), s(7))), (7, down(p(1), p(2)))]);
        assert!(read_layout(nested, None, 3).is_some());
        // Splits that do not join the panes, or that rappel never writes.
        let unknown = SplitRow {
            direction: None,
            ..right(p(0), p(1))
        };
        let open = SplitRow {
            second: None,
            ..right(p(0), p(1))
        };
        for (count, splits) in [
            (2, vec![(0, right(p(0), p(0)))]),
            (2, vec![(0, right(p(0), p(2)))]),
            (2, vec![(0, right(p(0), p(-1)))]),
            (2, vec![(1, right(p(0), p(1)))]),
            (2, vec![(0, right(p(0), s(1)))]),
            (2, vec![(0, right(p(0), p(1))), (1, down(p(0), p(1)))]),
            (3, vec![(0, right(s(1), p(0))), (1, down(s(0), p(1)))]),
            (3, vec![(0, right(p(0), p(1))), (1, down(p(1), p(2)))]),
            (2, vec![(0, unknown)]),
            (2, vec![(0, open)]),
        ] {
            assert_eq!(read_layout(rows(&splits), None, count), None, "{splits:?}");
        }
    }

    // Exercises the checks of the table of splits.
    // Simulates rows that another program writes: a share past either end,
    // a direction that rappel does not know, and a side that names both a
    // split and a pane, or neither.
    #[test]
    fn refuses_splits_that_rappel_never_writes() {
        let dir = scratch("checks");
        let path = dir.join("rappel.db");
        drop(Store::open(&path).unwrap());
        let connection = Connection::open(&path).unwrap();
        let insert = |direction: &str, share: f64, first: (Option<i64>, Option<i64>)| {
            connection.execute(
                "INSERT INTO splits (tab, node, direction, share, first_split, first_pane,
                     second_pane)
                 VALUES (x'00', 0, ?1, ?2, ?3, ?4, 1)",
                params![direction, share, first.0, first.1],
            )
        };
        // Each row breaks a check, and the table refuses it.
        for (direction, share, first) in [
            (RIGHT, 1.5, (None, Some(0))),
            (RIGHT, -0.5, (None, Some(0))),
            ("left", 0.5, (None, Some(0))),
            (DOWN, 0.5, (Some(1), Some(0))),
            (DOWN, 0.5, (None, None)),
        ] {
            let code = insert(direction, share, first)
                .err()
                .and_then(|error| error.sqlite_error_code());
            assert_eq!(
                code,
                Some(ErrorCode::ConstraintViolation),
                "{direction} {share} {first:?}"
            );
        }
        // A row as rappel writes it passes them.
        insert(RIGHT, 0.5, (None, Some(0))).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a tab whose splits do not fit its panes.
    // Simulates rows of panes that another program put in the store for a
    // tab that has no splits.
    #[test]
    fn keeps_the_first_pane_of_a_tab_whose_splits_are_broken() {
        let dir = scratch("broken-splits");
        let path = dir.join("rappel.db");
        let mut store = Store::open(&path).unwrap();
        let session = Session {
            tabs: vec![tab(None, Some("/home"))],
            active: None,
        };
        store.save(&session).unwrap();
        // Put in a pane of the tab through a connection of its own.
        let connection = Connection::open(&path).unwrap();
        connection
            .execute(
                "INSERT INTO panes (tab, place, directory) VALUES (?1, 1, ?2)",
                params![&session.tabs[0].id.to_bytes()[..], &b"/tmp"[..]],
            )
            .unwrap();
        // Reading keeps the first pane alone.
        assert_eq!(store.session().unwrap(), session);
        let _ = fs::remove_dir_all(dir);
    }

    // Exercises a store of the third schema version.
    // Simulates a store that a rappel without splits wrote, with a tab
    // whose program reported how to resume it, opened by a rappel that
    // keeps the panes of each tab.
    #[test]
    fn moves_a_store_of_version_3_to_this_version() {
        let dir = scratch("version-3");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rappel.db");
        // Write the schema of version 3 and a tab, as an older rappel did.
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE tabs (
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
                 PRAGMA user_version = 3;",
            )
            .unwrap();
        let id = TabId::new();
        connection
            .execute(
                "INSERT INTO tabs (id, place, directory, resume_command, resume_reported,
                     resume_user)
                 VALUES (?1, 0, ?2, 'lazygit', 1, 1000)",
                params![&id.to_bytes()[..], &b"/home"[..]],
            )
            .unwrap();
        drop(connection);
        // Opening it keeps the tab as one pane, and moves the store to the
        // schema of this version, which a new store has too.
        let mut store = Store::open(&path).unwrap();
        let mut kept = tab(None, Some("/home"));
        kept.id = id;
        kept.panes[0].resume = Some(Resume {
            command: vec!["lazygit".to_owned()],
            directory: None,
            reported: true,
            user: 1000,
        });
        assert_eq!(store.session().unwrap().tabs, std::slice::from_ref(&kept));
        let fresh = dir.join("fresh.db");
        drop(Store::open(&fresh).unwrap());
        assert_eq!(schema(&path), schema(&fresh));
        // The tab can keep its splits now.
        kept.panes.push(pane(Some("/tmp")));
        kept.layout = SavedLayout::Split {
            direction: SavedDirection::Down,
            share: 0.5,
            first: Box::new(SavedLayout::Pane(0)),
            second: Box::new(SavedLayout::Pane(1)),
        };
        let session = Session {
            tabs: vec![kept],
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
