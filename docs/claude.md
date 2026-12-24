# rappel and Claude Code

What rappel does with Claude Code, and the files of Claude Code that it
reads and writes. A change to any of it updates this file in the same
pull request.

| What                                 | Setting or command                                                            | Default        | Plan                                                                |
| ------------------------------------ | ----------------------------------------------------------------------------- | -------------- | ------------------------------------------------------------------- |
| The status of a session on its tab   | `notify-on-status-blocked`, `notify-on-status-done`, `notify-on-status-error` | `#true`        | `docs/plans/program-status.md`                                      |
| A sparkle on the tabs that run it    | `mark-claude-tabs`                                                            | `#true`        | `docs/plans/claude-tabs.md`                                         |
| Its sessions resumed after a restart | `resume-claude-sessions-on-start`, `resume-claude-sessions-prompt`            | `#false`, none | `docs/plans/resume-after-restart.md`, `docs/plans/resume-prompt.md` |
| Cards in the system monitor          | `rappel claude install`, `cards "claude-usage" "claude-sessions"`             | off            | `docs/plans/claude-card.md`                                         |

`<config>` below is `CLAUDE_CONFIG_DIR` when it is set, which rappel takes
only when it is absolute, and `~/.claude` otherwise, as for Claude Code.

## Files

| Path                                     | Written by               | What rappel does with it                                                                    |
| ---------------------------------------- | ------------------------ | ------------------------------------------------------------------------------------------- |
| `<config>/sessions/<pid>.json`           | Claude Code              | reads it for the resume and for the cards                                                   |
| `<config>/projects/<project>/<id>.jsonl` | Claude Code              | checks that it exists before a resume                                                       |
| `<config>/settings.json`                 | the user and Claude Code | `rappel claude install` and `uninstall` change it, `rappel uninstall --dry-run` reads it    |
| `$XDG_RUNTIME_DIR/rappel/claude.db`      | `rappel claude report`   | the system monitor reads it for the cards, and removes the subagents of sessions that ended |

Claude Code documents neither the sessions files nor their format; the
docs say only that "Session state is stored under your Claude Code config
directory" ([agent-view](https://code.claude.com/docs/en/agent-view.md)).
What rappel takes from them was seen with Claude Code 2.1.334 to 2.1.340
(`docs/plans/resume-after-restart.md`, `docs/plans/claude-card.md`):

- `pid`, which must match the name of the file.
- `procStart`, a string that equals field 22 of `/proc/<pid>/stat`, the
  start time of the process. rappel counts a file as a running session
  only when they match, so that a file left by a process that died, or a
  pid used again, does not count.
- `sessionId`, a UUID. `claude -r`, `/clear` and `/resume` write the new
  id to the file.
- `kind`, `interactive` for a session in a terminal, and `bg` for a
  background session of agent view. The resume takes only `interactive`,
  and the cards count every kind.
- `status`, such as `busy` or `idle`. A `!` command at the prompt shows
  `busy`. `shell` was seen too, with a meaning unknown: neither a `!`
  command nor a shell job of agent view showed it. The cards count it
  as not busy.
- `spare`, set in the file of a spare session that the daemon of agent
  view keeps ready for the next dispatch. The cards do not count it.
- `name`, the name of the session, whose first 64 characters the
  sessions list shows.
  Without one the list shows the last part of `cwd`, the directory of
  the session, and without either the first 8 characters of
  `sessionId`.

## The status of a session

Claude Code reports through OSC 7501, the Program Status Protocol, when
the terminal answers its query
([terminal-config](https://code.claude.com/docs/en/terminal-config.md#see-session-status-in-your-terminal)).
It sends `state=idle:app=claude-code` at start, `working` while a turn
runs, `done` at its end and `clear` before it exits. The docs call a
permission prompt waiting on the user, which the protocol names `blocked`
with `kind=permission`. `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` turns the
reports off.

rappel handles the protocol for any program (`docs/sequences.md`). A tab
shows `working` and `blocked` while they last, and `done` and `error`
until the tab shows. A `blocked`, `done` or `error` that comes while the
user is elsewhere posts a desktop notification, unless the
`notify-on-status-*` setting of that state is `#false`.

A tab whose reports name the app `claude-code` shows a sparkle whatever
its status, until the program ends, unless `mark-claude-tabs` is
`#false`. rappel knows Claude Code by this name, not by its process.

## Resume after a restart

With `restore-tabs`, which is on by default, and
`resume-claude-sessions-on-start #true`:

1. Each pane of a tab keeps the id of the Claude Code session that leads
   the foreground of its terminal. rappel reads the sessions file of that
   process at each status report of the pane, and takes the id only when
   the pid and the start time match and the kind is `interactive`. The
   tab store, a SQLite database of rappel (`crates/rappel-store`), keeps
   the id with the pane.
2. A pane of a restored tab whose session has a conversation file types
   `claude --resume <id>`
   ([CLI reference](https://code.claude.com/docs/en/cli-reference.md))
   and Enter once its shell waits for input with bracketed paste on.
   With `resume-claude-sessions-prompt "<text>"` it types
   `-- '<text>'` after the id, which Claude Code sends as the first
   prompt. Input from the user cancels it, and so does a shell that is
   not ready within 10 s.
3. rappel logs a warning with the reason when a session that it kept does
   not come back, and names the session. `rappel quit`, `rappel restart`
   and the quit of the indicator also warn of each pane that runs Claude
   Code without a session that rappel can resume, such as a background
   session. A logout or a reboot does not.

A program that told rappel how to resume it through the Program Resume
Protocol, with `resume-programs-on-start #true`, is resumed in place of
a Claude Code session (`docs/plans/program-resume.md`).

## The system monitor cards

The cards show what rappel reads of Claude Code, in indigo, each half as
wide as the CPU card (`crates/rappel-ui/AGENTS.md`). Both are labeled
`CLAUDE`, and a compact panel leaves the label out when the values need
its room. A left press on either opens its list by it. Like every card,
they need `enabled #true` in `system-monitor`.

- The usage card shows the share used of the 5-hour and the weekly usage
  limits, `5H` and `7D`, as text and on a dial with a ring per limit, the
  5-hour one outside. The shares sit side by side when the card has room
  for them beside the dial, and one over the other otherwise. A ring turns amber past `warning` and red past
  `critical` of `system-monitor`, as the bars of the other cards do. A
  mark on each ring stands at the share of its window that has passed,
  so that a ring past its mark uses the limit faster than its window
  runs.
- The sessions card shows how many sessions of the user on this machine
  are busy, over how many run, and under `SUB` how many subagents they
  run. The busy sessions and the subagents are amber, and gray at zero.
  A count past 99 shows 99 in red.
- Before the first reading the counts are dashes. A limit that no report
  gave, or whose window has reset, shows a dash and a bare ring.
- When the cards need the room, the disk card takes half a width.
- The usage list has a row per limit: the share used, the day and the
  time it resets in the local time zone on a 24-hour clock, such as
  `today at 14:30`, `tomorrow at 01:15` or `Fri 12 Dec at 09:00`, and the
  time left, such as `2h 10m` or `2d 18h`. The local time zone comes
  from `TZ`, else from `/etc/localtime`, and is UTC when neither gives
  one
  ([TimeZone::system](https://docs.rs/jiff/1.1.1/jiff/tz/struct.TimeZone.html#method.system)).
- The sessions list shows up to eight of the sessions that the card
  counts, the busy ones first, then those with the most subagents, then
  by name: the name, whether it is busy, and its subagents.
- The note under each list names `rappel claude install`, which the
  limits and the count of the subagents need. The sessions show without
  it.

Claude Code gives no list of the subagents and no source of the limits
other than its hooks
([hooks](https://code.claude.com/docs/en/hooks.md)) and its status line
([statusline](https://code.claude.com/docs/en/statusline.md)), so rappel
installs a command of its own in both.

### Commands

| Command                   | What it does                                                                                           |
| ------------------------- | ------------------------------------------------------------------------------------------------------ |
| `rappel claude`           | prints the settings that install adds                                                                  |
| `rappel claude install`   | adds them to `<config>/settings.json`                                                                  |
| `rappel claude uninstall` | removes them and the database; `rappel uninstall` runs it                                              |
| `rappel claude report`    | the command that Claude Code runs; keeps what it reads on stdin in `$XDG_RUNTIME_DIR/rappel/claude.db` |

Install adds this, with the absolute path of the rappel that runs it,
in single quotes:

```json
{
  "statusLine": {
    "type": "command",
    "command": "'/home/user/.local/bin/rappel' claude report || true"
  },
  "hooks": {
    "SubagentStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "'/home/user/.local/bin/rappel' claude report || true"
          }
        ]
      }
    ],
    "SubagentStop": ["the same group"],
    "TeammateIdle": ["the same group"],
    "SessionStart": ["the same group"],
    "SessionEnd": ["the same group"]
  }
}
```

- Install fails when no executable `claude` is in `PATH`, when another
  `statusLine` is set, since Claude Code runs only one, and when the
  settings do not parse, are not an object, or have `hooks` or one of
  the five events in another shape. It changes nothing then.
- A command of rappel is a quoted absolute path followed by
  ` claude report || true`. Install replaces those, so that it can run
  again after rappel moves, and uninstall removes only those, with the
  groups, events and `hooks` that they leave empty. Both keep every
  other key and hook, in their order.
- Both write the whole file again, with an indent of 2 spaces, to a
  temporary file beside the settings, and rename it over them, with the
  mode the file had, or 0600 for a new one. When the settings are a link,
  they write where it points. They write nothing when nothing changes.
- `|| true` keeps a failure of rappel from failing the hook. A hook that
  exits with 2 would keep a subagent or a teammate from stopping.
- `rappel claude report` prints nothing, so the status line of Claude
  Code is empty, and nothing reaches the context of Claude from
  `SessionStart`. With a status line set, Claude Code also stops showing
  some hints of its footer, such as `? for shortcuts`
  ([statusline](https://code.claude.com/docs/en/statusline.md)).

### The database

`$XDG_RUNTIME_DIR/rappel/claude.db` is a SQLite database, with mode 0600
in a directory with mode 0700. `$XDG_RUNTIME_DIR` is usually
`/run/user/<uid>`, which lives in memory and is emptied when the user
logs out. When it is not an absolute path, `rappel claude report` keeps
nothing.

| Table       | Columns                     | A row                                                                     |
| ----------- | --------------------------- | ------------------------------------------------------------------------- |
| `subagents` | `session`, `agent`          | a running subagent, by the `session_id` and the `agent_id` of its reports |
| `limits`    | `name`, `used`, `resets_at` | a window of the limits, `five_hour` or `seven_day`                        |

- The database keeps the rollback journal, so that it is one file at
  rest, with `claude.db-journal` beside it only during a write, and
  `synchronous` at `OFF`. A write waits up to 1 s for the lock.
- `user_version` holds the version of the schema, now 1. A database
  without it or of an older version gets this schema with its data gone,
  since the hooks report again. One of a newer version is left alone,
  and a file that SQLite cannot read as a database is removed and made
  again.
- `SubagentStart` adds the subagent, and `SubagentStop` and
  `TeammateIdle` remove it. `SubagentStart` also fires when a subagent
  resumes and when a teammate takes a new message, so a subagent counts
  once.
- `SessionEnd` removes the subagents of its session, and `SessionStart`
  those of every session that no sessions file names, which covers a
  session that was killed.
- Any other report is taken for the status line. One with `rate_limits`
  replaces the rows of `limits` with its windows `five_hour` and
  `seven_day`, each with `used_percentage`, from 0 to 100, and
  `resets_at`, in Unix seconds, and leaves out a window that the report
  lacks. A report without `rate_limits`, such as of another event, keeps
  them as they are. Every session reports the limits of the same
  account, so the last one wins. Claude Code sends them only to Pro, Max
  and Ultra subscribers, after the first reply of a session.
- A `session_id` that is not a UUID, or an `agent_id` that is not 1 to 64
  letters, digits, `-` or `_`, is ignored.

### What the system monitor reads

The thread of the system monitor reads Claude Code at each sample while
either card shows in a visible rappel, and never otherwise:

- Each `<config>/sessions/<pid>.json` that is a running session, as
  above, counts as a session unless it is a spare, and as a busy one
  when its `status` is `busy`.
- The subagents of a session count only while that session runs. When
  every sessions file read and parsed, the thread tells the database
  which sessions run, which removes the subagents of the others. A file
  that does not parse, such as one that Claude Code is writing, stops
  that removal until the next sample.
- A window of `limits` counts while its `resets_at` is ahead. The share
  of the window that has passed comes from its `resets_at` and its
  length, 5 hours or 7 days, and the time left and the day and time of
  the reset in the usage list from its `resets_at` in the local time
  zone.
- A sample that finds the database locked past its wait, or cannot read
  it, counts what the last one read, and the samples of the next minute
  leave the database alone.
