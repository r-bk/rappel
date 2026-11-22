# 0005. SQLite as the store

- Status: accepted
- Date: 2026-11-22

## Context

Step 5 of the daily driver plan brings the tabs of the band back after a
restart, as vision 16 asks and as Guake does by default
([gschema](https://github.com/Guake/guake/blob/3.10.1/guake/data/org.guake.gschema.xml#L34-L48)).
The plan first wrote them to a small KDL file, `session.kdl`.

The maintainer plans a history of the tabs for later, kept encrypted, that
the user can search. Its store is to be chosen now, so that the tabs start
in it and need no move later.

- A history kept by tab needs an id that follows the tab through moves
  and restarts, which the place of a tab does not give.
- SQLite searches text with FTS5, which the SQLite that `libsqlite3-sys`
  bundles has
  ([build.rs](https://github.com/rusqlite/rusqlite/blob/v0.43.0/libsqlite3-sys/build.rs#L172-L181)).
  The same crate builds SQLCipher instead with its `bundled-sqlcipher`
  feature
  ([Cargo.toml](https://github.com/rusqlite/rusqlite/blob/v0.43.0/libsqlite3-sys/Cargo.toml)),
  which encrypts all the data in the file of the database
  ([README](https://github.com/sqlcipher/sqlcipher/blob/v4.20.0/README.md#features)).
- `rusqlite` and `libsqlite3-sys` are MIT
  ([LICENSE](https://github.com/rusqlite/rusqlite/blob/v0.43.0/LICENSE)),
  SQLite is in the public domain
  ([copyright](https://www.sqlite.org/copyright.html)), and `rusqlite`
  offers a safe API, so rappel's crates keep forbidding unsafe code.
- The XDG Base Directory spec gives `$XDG_STATE_HOME` to state that an
  application reuses after a restart and to its history
  ([spec](https://specifications.freedesktop.org/basedir/latest/)).

## Decision

- rappel keeps its state in a SQLite database,
  `$XDG_STATE_HOME/rappel/rappel.db`, through `rusqlite` with the SQLite
  that it bundles. A crate of its own, `rappel-store`, owns it, and no type
  of `rusqlite` leaves that crate.
- Each tab gets a random UUID of version 4
  ([RFC 9562](https://www.rfc-editor.org/rfc/rfc9562#section-5.4)), 122
  random bits, when it opens, which it keeps through moves and restarts. A
  UUID is the standard text form of a random id, so the same id can name
  the tab outside rappel, as the notifications of step 8 will. The tabs are
  rows keyed by that id, with their place, the name that the user gave them
  and their directory.
- The file is the user's alone, mode 0600 in a directory of mode 0700. The
  journal is WAL with `synchronous` at `NORMAL`. The schema carries its
  version in `user_version`, and a store of a newer version is left
  alone. A file that SQLite cannot read, or whose pages fail its quick
  check, moves aside, and a new store starts.
- Encryption and the history come later, each with its own decision: the
  key, the crypto library that SQLCipher needs, and what the history holds.

## Consequences

- The tabs of the band, and later their history, live in one database
  with transactions, so that a crash never leaves half a write.
- A future history can be searched with FTS5 and encrypted with SQLCipher
  without a move of the data between stores.
- The build compiles SQLite's C code, and the binary carries SQLite.
- Writes go through SQLite, which can take longer than a frame when it
  syncs, so the binary writes from a thread of its own.
- Keeping terminal text in the history will change vision 18, since rappel
  keeps no text of the terminal today.

## Alternatives

- **A KDL file, `session.kdl`.** Enough for the tabs alone, but a history
  that the user searches would need a second store, and a move of the
  tabs into it.
- **`redb`**, a transactional key-value store in pure Rust, MIT OR
  Apache-2.0
  ([README](https://github.com/cberner/redb/blob/v5.0.0/README.md),
  [Cargo.toml](https://github.com/cberner/redb/blob/v5.0.0/Cargo.toml)).
  It reads values by their keys, with no queries and no search of text, and
  it encrypts nothing, so encryption would be rappel's own, per value, and a
  search would have to decrypt the whole history.
- **The SQLite of the system.** It saves the build of SQLite, but its
  version and options are the distribution's, and SQLCipher is not the
  system's SQLite.
