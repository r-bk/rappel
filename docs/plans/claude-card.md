# Claude Code cards in the system monitor

Status: done.

## Why

The maintainer runs many Claude Code sessions, some with subagents, and
wants to see in the system monitor how many sessions and subagents run,
and how much of the 5-hour and the weekly usage limits is used.

## What Claude Code offers

Checked against Claude Code 2.1.339, its docs and this machine:

- Every running Claude Code process keeps a file
  `<config>/sessions/<pid>.json`, `<config>` being `CLAUDE_CONFIG_DIR`
  or `~/.claude`, which rappel already reads to resume sessions
  (`docs/plans/resume-after-restart.md`). The file is not documented.
  It holds `sessionId`, `procStart` and `status`, such as `busy` or
  `idle`. With 2.1.340 a `!` command at the prompt shows `busy`, and
  the daemon that `claude agents` starts keeps spare sessions ready,
  whose files have `kind` `bg` and `spare` set. A `status` of `shell`
  was seen too, and neither a `!` command nor a shell job of agent view
  showed it. `claude agents --json` prints the same sessions and is
  documented
  ([agent-view](https://code.claude.com/docs/en/agent-view.md)), but
  each call took 0.05 s and about 105 MB here.
- No source lists the subagents of a session: agent view shows no rows
  for them ([agent-view](https://code.claude.com/docs/en/agent-view.md)),
  and a message to a session over its inbox socket reaches its Claude as
  a prompt, which counts toward usage
  ([cross-session messaging](https://code.claude.com/docs/en/cross-session-messaging.md)).
  Transcripts are internal and "can break on any release"
  ([sessions](https://code.claude.com/docs/en/sessions.md)).
- Hooks are commands in the settings that Claude Code runs on events,
  with a JSON object on stdin, through `sh -c`
  ([hooks](https://code.claude.com/docs/en/hooks.md)):
  - `SubagentStart` and `SubagentStop` get `session_id`, `agent_id` and
    `agent_type`. `SubagentStart` also fires when a subagent resumes,
    and each time an in-process teammate of an agent team handles a new
    message. `SubagentStop` also fires for internal agents, such as
    prompt suggestions. For the built-in web-fetch subagent both run
    from managed settings only.
  - `TeammateIdle` fires when a teammate is about to go idle, with its
    `agent_id` since 2.1.290.
  - Exit 2 from `SubagentStop` keeps the subagent from stopping, and
    from `TeammateIdle` keeps the teammate working. Any other non-zero
    exit is a non-blocking error.
  - A hook blocks Claude until it ends, unless it has `"async": true`.
- The status line command gets a JSON object on stdin, and what it
  prints is the status line
  ([statusline](https://code.claude.com/docs/en/statusline.md)). Its
  `rate_limits.five_hour` and `rate_limits.seven_day` carry
  `used_percentage`, from 0 to 100, and `resets_at`, in Unix seconds.
  They come only for Pro, Max and Ultra subscribers, after the first API
  response of the session, each window may be absent, and Claude Code
  drops a window once its `resets_at` passes. The command runs at
  session start, after each assistant message, after `/compact`, and
  when a window reaches its `resets_at`, among others.
- No other documented source carries the limits: no OpenTelemetry
  metric ([monitoring](https://code.claude.com/docs/en/monitoring-usage.md)),
  no CLI command, and `claude mcp serve` offers Claude Code's tools only
  ([mcp](https://code.claude.com/docs/en/mcp.md#use-claude-code-as-an-mcp-server)).
- Settings files are strict JSON, and Claude Code reloads them when they
  change, hooks included, so running sessions take new hooks without a
  restart. Claude Code writes `~/.claude/settings.json` itself, such as
  for the theme
  ([settings](https://code.claude.com/docs/en/settings.md)).

## What

1. **docs: add the plan.**
2. **store: add a store of the reports of Claude Code.** `rappel-store`
   gains a database of the subagents and the limits, at a path that the
   caller names. It makes the directory with mode 0700 and the file with
   mode 0600, keeps the rollback journal, so that the database is one
   file at rest, and sets `synchronous` to `OFF`. A write waits up to
   1 s for the lock, through SQLite's busy timeout, and a transaction
   starts with `BEGIN IMMEDIATE`, since SQLite does not wait on a
   transaction that read first and then writes
   ([busy handler](https://www.sqlite.org/c3ref/busy_handler.html)).
   The schema has a version in `user_version`: a database without one
   or of an older version gets the schema of this one, its data gone, a
   database of a newer version is left alone, and a file that SQLite
   cannot read as a database is removed and made again. It records the
   start and the stop of a subagent, the end of a session, which removes
   its subagents, the sessions that run, which removes the subagents of
   any other, and the limits, and reads the subagents of each session
   and the limits.
3. **app: coding: extract the reads of a Claude Code sessions file**,
   so that step 4 reads them too.
4. **app: add a command that keeps the reports of Claude Code.**
   `rappel claude report` reads the JSON that a hook or the status line
   gives on stdin and keeps what it says in
   `$XDG_RUNTIME_DIR/rappel/claude.db`:
   - `SubagentStart` adds the subagent, by `session_id` and `agent_id`,
     once. `SubagentStop` and `TeammateIdle` remove it, and a stop
     without its start changes nothing.
   - `SessionEnd` removes the subagents of its session, and
     `SessionStart` those of every session that no sessions file names,
     which covers a session that was killed.
   - Any other report is taken for the status line, which keeps
     `rate_limits` when the report has it: `five_hour` and `seven_day`,
     each with `used_percentage` and `resets_at`, and without a window
     that the report lacks. A report without `rate_limits` keeps the
     limits as they are, so the other events of hooks change nothing.
     The status line has no `hook_event_name` today, but nothing
     promises that it never will.
   - It prints nothing, since Claude Code adds what a `SessionStart`
     hook prints to Claude's context
     ([hooks](https://code.claude.com/docs/en/hooks.md)).
   - A `session_id` that is not a UUID, or an `agent_id` that is not 1
     to 64 letters, digits, `-` or `_`, is ignored. Without an absolute
     `XDG_RUNTIME_DIR` the command keeps nothing.
   - It exits 1 when it cannot read stdin, when stdin is not a JSON
     object, and when it cannot write, and 0 otherwise, never 2.
5. **app: add the commands that install the Claude Code settings.**
   `rappel claude` prints the settings that `rappel claude install`
   merges into `<config>/settings.json`: `statusLine` and the hooks
   `SubagentStart`, `SubagentStop`, `TeammateIdle`, `SessionStart` and
   `SessionEnd`, each with the command `'<rappel>' claude report ||
   true`, `<rappel>` being the absolute path of the rappel that runs
   install. `rappel claude uninstall` removes them, and the database.
   - Install fails without an executable `claude` in `PATH`, and when
     the file does not parse, is not an object, has `hooks` or one of
     the five events in another shape, or has a `statusLine` of another
     command. It changes nothing then.
   - A command of rappel is a quoted absolute path followed by
     ` claude report || true`. Install replaces those, so that a rappel
     that moved points the hooks at itself, and adds nothing twice.
     Uninstall removes them, and the groups, events and `hooks` that
     they leave empty.
   - Both write nothing when nothing changes. Otherwise they write a
     temporary file next to the file, or next to the file a link points
     to, with the mode of the old file or 0600, and rename it over that
     file. They keep the order of the keys, which needs serde_json's
     `preserve_order`.
   - `cargo xtask uninstall-dev` runs `rappel claude uninstall` of the
     copy it removes, so that no hook points at a missing rappel. A
     failure only warns, since the commands end in `|| true`.
6. **app: read the Claude Code sessions and the reports.** When asked,
   the thread of the system monitor reads, at each sample, the sessions
   files of any kind but the spares of agent view, checked by pid and
   `procStart` as for resume, and
   from the database the subagents of each running session and the
   limits, without a window whose `resets_at` passed. It tells the
   database which sessions run, which removes the subagents of the
   others. It does not while a sessions file does not read or parse,
   since Claude Code may be writing it and it may name that session.
   A reading that finds the database locked past its wait keeps the
   last one, and the next readings leave the database alone for a
   minute, so that a database that keeps failing, such as one of a newer
   rappel, logs a warning a minute rather than a second. Step 10 asks
   for it while a card of Claude Code shows.
7. **render: draw rings.** A row gains rings: the part of the band
   inside a circle, given by its box, its thickness, the turn where it
   starts and the turn it sweeps, and its color, which the GPU and the
   CPU paint with smooth edges.
8. **ui: add the cards of Claude Code**, each half as wide as a card of
   CPU, as memory is, and without a list:
   - The usage card: `CLAUDE` over `5H` and `7D` with their shares,
     side by side and larger when the card has room for them beside the
     dial, else one over the other, and at the right a dial whose outer ring is the 5-hour
     limit and whose inner ring is the weekly one. A ring is indigo up
     to `warning`, then amber, then red past `critical`, as the bars
     are, and a mark across it stands at the share of its window that
     has passed, so that usage past the mark runs ahead of time. In led
     a ring is 20 segments. The dial goes when the card is too narrow
     for it beside the text.
   - The sessions card: the captions `CLAUDE` and `SUB`, under them
     the busy sessions over all sessions, and at the right the
     subagents, in seven-segment digits of one size. Each count has two
     places, and a count above 99 shows 99 in red. The busy and the
     subagent counts are amber, since both mean work going on, and gray
     at zero; the sessions are indigo. Led shows the unlit segments
     faintly, glow gives the digits a halo, and fill writes the counts
     in its font, the sessions in the ink on its indigo card. Digits
     that do not fit get smaller.
   - `compact` writes the same values as text in the same colors,
     without the dial and the segments, and leaves the label out when
     the values need its room.
   The maintainer reviewed their look in mockups.
9. **ui: halve the disk card when the cards need the room.** Disk takes
   half a width when the cards shown would take more than the five
   default cards do, 4.5 widths, so that the cards of another kind,
   such as Claude Code's, take less room from the others: one half
   card then takes none.
10. **app: offer the Claude Code cards in the cards setting.** `cards`
    takes `claude-usage` and `claude-sessions`, which are not among its
    defaults, and `DEFAULTS` names them. The thread reads Claude Code
    while either shows in a visible rappel. The binary gives the usage
    card the share of each window that has passed, from its `resets_at`
    and its length, 5 hours or 7 days.
11. **Open a list from each card of Claude Code**, in a pull request of
    its own stacked on this one: `ui: add the lists of the Claude Code
    cards`, then `app: open the lists of the Claude Code cards`. A left
    press on a card opens a list by it, as on the other cards, in indigo
    and without tabs:
    - The usage list has a row per limit: its share, when it resets in
      the local time zone on a 24-hour clock, such as `today at 14:30`,
      `tomorrow at 01:15` or `Fri 12 Dec at 09:00`, and the time left,
      such as `2h 10m` or `2d 18h`. jiff gives the local time zone,
      which the standard library does not. The binary turns `resets_at`
      into a day and a time, and `rappel-ui` writes the words, so that
      the crate and its tests need no time zone.
    - The sessions list has a row per counted session, eight at most,
      the busy ones first, then those with the most subagents, then by
      name: its name, whether it is busy, and how many subagents it
      runs. The name is `name` of the sessions file, else the last part
      of `cwd`, else the start of the session id, up to 64 characters.
      The thread keeps each session for it, not only the counts.
    - The note under each list names `rappel claude install`, without
      which the usage card shows dashes and the sessions card no
      subagents.
    - Neither list asks the thread for the programs, the memory or the
      CPU, as the network list does not.

`docs/vision.md` (13) changes with step 10, and the `AGENTS.md` of each
crate with the step that changes what it describes. A commit records the
change in `CHANGELOG.md`, and the last one describes in `docs/claude.md`
all that rappel does with Claude Code.

## Decisions and their reasons

| Decision                                                                | Reason                                                                                                                                                                                                                               |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Count the subagents through hooks                                       | Nothing else that is documented lists them. The maintainer chose hooks over reading the transcripts, which are internal and large: one live transcript here holds 233 MB                                                             |
| Take the limits from the status line                                    | The only documented source of them                                                                                                                                                                                                   |
| `rappel claude report` writes a database rather than messages to rappel | A hook that runs while rappel does not, before it starts or while it restarts, is not lost, and a hook never starts rappel or waits on it                                                                                            |
| A SQLite database rather than a file per subagent                       | Chosen by the maintainer: one file holds all of it, and the end of a session removes its subagents in one statement. `rappel-store` builds SQLite already                                                                            |
| Keep the database in `$XDG_RUNTIME_DIR/rappel`                          | rappel keeps the files of resume there already. The directory is a tmpfs that logout empties, so no subagent outlives the session of the user                                                                                        |
| The rollback journal rather than WAL                                    | WAL keeps a `-wal` and a `-shm` file next to the database ([WAL](https://www.sqlite.org/wal.html)). The writes are a few rows, so a reader holds them up for microseconds                                                            |
| `synchronous` at `OFF`                                                  | It risks the database only when the system crashes ([pragma](https://www.sqlite.org/pragma.html#pragma_synchronous)), which empties the tmpfs anyway                                                                                 |
| Remove the subagents at `SessionEnd` and prune at `SessionStart`        | The thread of the system monitor prunes only while a card shows, and a stop that never came, such as of a killed subagent, would otherwise keep a count                                                                              |
| Run the hooks without `async`                                           | The start and the stop of a short subagent could otherwise run out of order and leave its file behind. The command takes milliseconds                                                                                                |
| Append `\|\| true` to the commands                                      | Exit 2 keeps a subagent or a teammate from stopping, and a mistake on rappel's command line exits 2, as an older rappel without `claude report` would                                                                                |
| Take the sessions from the sessions files                               | rappel reads them already, without a process per sample. `claude agents --json` would cost 0.05 s and about 105 MB at each call                                                                                                      |
| Count every session of the user on this machine                         | Chosen by the maintainer. The limits are the account's in any case                                                                                                                                                                   |
| Fail when another `statusLine` is set                                   | Chosen by the maintainer. Claude Code runs one status line command, and rappel does not take another's place                                                                                                                         |
| Name rappel by its absolute path                                        | Chosen by the maintainer, as `cargo xtask install-dev` points its files at its copy. The hooks then do not depend on the `PATH` that Claude Code runs with                                                                           |
| `rappel claude install`, which first checks that `claude` is in `PATH`  | Asked by the maintainer, like `rappel terminfo install`                                                                                                                                                                              |
| Two half cards, without the time left until a reset                     | Chosen by the maintainer in mockups: five numbers, in two cards that each fit half a width                                                                                                                                           |
| A mark on each ring where its window stands                             | Chosen by the maintainer in mockups over the time left as text, which fits only a wider card. The limits are the account's, so each has one reset                                                                                    |
| `CLAUDE` as the label of both cards                                     | Asked by the maintainer, so that the cards say whose they are; chosen in mockups over the sparkle of the tabs                                                                                                                        |
| Lists of the limits and of the sessions that a press opens              | Chosen by the maintainer over a tooltip: the cards have no room for them, the other cards open a list on a press, and the panel takes no motions of the pointer                                                                      |
| jiff for the local time zone                                            | Chosen by the maintainer over chrono, which is unmaintained ([RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)) and fails cargo-deny. In a trial jiff added about 400 KB to a release binary, chrono about 95 KB |
| The shares side by side when they clear the dial                        | Chosen by the maintainer in mockups over larger stacked shares alone: with the seven cards the usage card has the room on screens 1920 px wide and more                                                                              |
| A dial with a ring per limit, and seven-segment digits for the counts   | Chosen by the maintainer in mockups                                                                                                                                                                                                  |
| Amber for the busy sessions and the subagents                           | Both mean work going on: a subagent counts from its start to its stop, and a teammate until it goes idle                                                                                                                             |
| Halve Disk only when the cards need the room                            | Chosen by the maintainer: the default cards keep their look, and later kinds of cards make room the same way                                                                                                                         |
| Leave the Claude Code cards out of the default `cards`                  | Without the settings of step 5 they have nothing to show                                                                                                                                                                             |
| Indigo for the card rather than the orange of Claude                    | The orange stays less than 12 apart from the amber and the red of the levels in OKLab under color blindness, which the cards keep (`crates/rappel-ui/AGENTS.md`)                                                                     |
| Write where a link to the settings points                               | Settings are often kept in a dotfiles directory behind a link, and a rename over the link would replace it with a file                                                                                                               |

## Hidden behaviour changes

- Step 5: serde_json's `preserve_order` applies to every crate of the
  build, so a JSON object that rappel builds keeps the order of its
  keys rather than sorting them. No output changes: the harness
  serializes strings alone, and `limits` already holds its keys in
  sorted order.
- Step 5: `cargo xtask uninstall-dev` changes the Claude Code settings
  when rappel installed into them.

## Limits

- Not seen: sessions on other hosts, cloud sessions, sessions under
  another `CLAUDE_CONFIG_DIR`, and the reports of a session started
  without `XDG_RUNTIME_DIR`, such as over ssh to this machine.
- Subagents that run when `rappel claude install` runs are not counted,
  nor are the web-fetch subagents.
- A teammate stays counted until it goes idle.
- A session whose `status` is `shell`, whose meaning is unknown, counts
  as not busy.
- The limits change only when a session gets a reply, so while every
  session idles the card shows the last ones, until they reset. Two
  sessions of different accounts overwrite each other's limits.
- Claude Code and rappel write the same settings file. A change that
  Claude Code writes between rappel's read and its rename is lost.
- The sessions files are not documented, and may change. A sessions
  file that never parses keeps the subagents of killed sessions until it
  goes.
- A hook waits up to 1 s for the lock of the database, and Claude waits
  for the hook.
- The usage list shows the times in UTC when neither `TZ` nor
  `/etc/localtime` gives a time zone
  ([TimeZone::system](https://docs.rs/jiff/1.1.1/jiff/tz/struct.TimeZone.html#method.system)).

## Progress

- [x] Plan
- [x] The store of the reports
- [x] `rappel claude report`
- [x] `rappel claude`, `install` and `uninstall`
- [x] The reading of the sessions and the reports
- [x] Rings
- [x] The cards
- [x] Disk at half a width
- [x] The cards in `cards`
- [x] The lists of the cards of Claude Code
