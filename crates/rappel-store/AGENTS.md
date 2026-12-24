# rappel-store

The store of rappel's state, a SQLite database (vision 6.1, 16, ADR
0005). The root `AGENTS.md` applies; these invariants add to it.

- The only IO is the database that the caller names and its directory. No
  threads, and no workspace crate (vision 6.2): the binary decides when to
  read and write, and on which thread.
- No type of `rusqlite` crosses the public API, so that the database
  stays inside this crate.
- `rusqlite` builds the SQLite that it bundles, with FTS5 for the search of
  the history to come
  ([build.rs](https://github.com/rusqlite/rusqlite/blob/v0.43.0/libsqlite3-sys/build.rs#L172-L181)),
  so that rappel does not depend on the SQLite of the system.
- `path` follows the XDG Base Directory spec: `$XDG_STATE_HOME`, or else
  `$HOME/.local/state`, and a variable that holds no absolute path counts
  as unset ([spec](https://specifications.freedesktop.org/basedir/latest/)).
  The spec gives that directory to state that an application reuses after
  a restart, and to history.
- `files` names every file that `Store::open` makes at a path, the one it
  moves aside included, so that `rappel uninstall --purge` removes them.
- `Store::open` makes the directory of the database with mode 0700 and the
  file with mode 0600 before SQLite opens it, since the names and the
  directories of the tabs, and later their history, are the user's alone.
  It sets the journal to WAL, with `synchronous` at `NORMAL`, so that a
  write waits for no sync of the file and a crash loses at most the last
  writes, never the database
  ([pragma](https://www.sqlite.org/pragma.html#pragma_synchronous)).
- The schema has a version in `user_version`, which `Store::open` reads
  before anything else. A store without one gets the schema of this
  version, and a store of an older version takes the steps from its
  version to this one, in one transaction. A store of a newer version is
  left alone, and opening it fails with `NEWER_STORE`, so that an older
  rappel never changes what a newer one wrote. A file that SQLite cannot
  read as a database, or whose pages fail SQLite's quick check at open,
  moves aside to the same name with `.bak`, and a new store starts, so
  that rappel starts with one tab rather than with a store that fails at
  every read.
- A tab has a `TabId`, a UUID of version 4
  ([RFC 9562](https://www.rfc-editor.org/rfc/rfc9562#section-5.4)) of 122
  bits from `getrandom`, which it keeps through moves and restarts. Should
  the kernel give no random bytes, the bits come from the clock, a counter
  and the process.
- The active tab is a flag on its row, which a partial unique index keeps
  to one tab at most, so it cannot name a tab that is gone.
- `Store::save` writes a whole session in one transaction: every tab at its
  place, the tabs that are gone removed, and the flag of the active tab. A
  directory is kept as the bytes of its path, so that one that is not UTF-8
  comes back as it was. The id of a tab's Claude Code session is kept as
  text, as the binary gives it. The resume command of a tab is kept as
  its elements joined by newlines, which the Program Resume Protocol
  keeps out of every element, and a command without elements or with a
  newline in one is kept as none. The command, its directory, whether the
  directory came from the program and the user it ran as are kept
  together or not at all. `Store::session` reads the tabs by place, and
  the one with the flag as the active tab.
- The first pane of a tab is kept on the row of its tab, as a tab was
  before it had panes, so that a tab with one pane keeps the row it had.
  The panes past the first are rows of a table of their own, which
  `Store::save` writes anew each time. A tab of more than one pane keeps
  the place of its focused pane on its row, and its splits as rows of a
  table of their own, which `Store::save` writes anew too. A split has a
  number in its tab, 0 for the outermost one, its direction, the share of
  its first side, and on each side either the number of a split or the
  place of a pane among the panes of the tab. The checks of the table
  keep the share between 0 and 1, and give each side a split or a pane,
  never both. `Store::session` keeps only the first pane of a tab whose
  splits do not join each of its panes once, from split 0 on.
- `ClaudeStore` keeps what the hooks and the status line of Claude Code
  report, the subagents of each session and the usage limits, in a
  database of its own at a path that the caller names. Its data lasts as
  long as the sessions, so it keeps the rollback journal, one file at
  rest, with `synchronous` at `OFF`, which risks the database only when
  the system crashes
  ([pragma](https://www.sqlite.org/pragma.html#pragma_synchronous)).
  A connection waits up to 1 s for a lock, and a transaction that writes
  starts with `BEGIN IMMEDIATE`, since SQLite does not wait for one that
  read first and then writes
  ([busy handler](https://www.sqlite.org/c3ref/busy_handler.html)). A
  database without this version, or of an older one, gets this schema
  with its data gone, since the hooks report again. One of a newer
  version is left alone, and opening it fails with `NEWER_STORE`. A file
  that SQLite cannot read as a database is removed with its journal, and
  a new store starts. `ClaudeStore::remove` removes both, for
  `rappel claude uninstall`.
- A subagent is kept once per session and agent id, since `SubagentStart`
  fires again when a subagent resumes.
- Tests make their databases under the temporary directory, one per test,
  and remove them.
