# A first prompt for resumed Claude Code sessions

Status: done.

## Why

A Claude Code session that rappel resumes after a restart waits for the
user, who usually has to tell it to go on (`resume-after-restart.md`).
The maintainer wants rappel to send a prompt of the user's choice to each
session that it resumes.

## What Claude Code offers

- `claude -r "<session>" "query"` resumes the session and sends the query
  as its first prompt
  ([CLI reference](https://code.claude.com/docs/en/cli-reference.md)).
- On Pro, Max and Ultra plans, a long conversation resumed after a long
  break or on another model can show the "Resume this conversation?"
  dialog first
  ([sessions](https://code.claude.com/docs/en/sessions.md#the-resume-this-conversation-dialog)).
  Not checked: what happens to the prompt then.

## What

1. **docs: add the plan.**
2. **app: support a first prompt for resumed Claude Code sessions.** A
   setting `resume-claude-sessions-prompt "<text>"`, unset by default.
   With it and `resume-claude-sessions-on-start #true`, a restored tab
   types `claude --resume <id> -- '<text>'` and Enter. Each `'` and `\`
   of the text goes outside the single quotes, escaped with a backslash. A
   text with a control character is a problem of the config, and rappel
   keeps no prompt; an empty text keeps none either.

The vision (5.3) and `crates/rappel/AGENTS.md` change with step 2.
`CHANGELOG.md` records the change.

## Decisions and their reasons

| Decision                                     | Reason                                                                                                                                                                                                       |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Pass the prompt as an argument of `--resume` | Claude Code documents it; typing it into Claude Code would mean waiting for its input box                                                                                                                    |
| Single quotes, with `'` and `\` outside them | Inside single quotes fish reads `\'` and `\\` as escapes, and bash, zsh and dash do not ([fish](https://fishshell.com/docs/current/language.html#quotes)); outside them all four read `\'` and `\\` the same |
| `--` before the prompt                       | `claude` reads an argument that starts with `-` as an option and exits with `unknown option` (2.1.335), so a prompt such as `-1 go on` would stop the resume                                                 |
| No quote that closes right before one opens  | zsh with `RC_QUOTES` reads `''` inside single quotes as a quote ([zsh](https://zsh.sourceforge.io/Doc/Release/Options.html))                                                                                 |
| Reject a control character                   | A newline or a tab would reach the line editor as Enter or as completion, and an escape as a key                                                                                                             |
| Unset by default                             | A prompt starts a turn of Claude Code without a keypress, which counts against the user's limits and can run tools                                                                                           |

## Hidden behaviour changes

- None: without the setting rappel types what it typed before.

## Limits

- The prompt goes to the shell's history with the command, and is in the
  argument list of `claude`, which other local users can read from
  `/proc/<pid>/cmdline` unless `/proc` is mounted with `hidepid`
  ([proc(5)](https://man7.org/linux/man-pages/man5/proc.5.html)).
- A shell that is neither POSIX nor fish but turns bracketed paste on,
  such as nushell, can read a prompt with `'` or `\` differently: nushell
  0.111.0 rejects `'it'\''s'`. A prompt without them works.
- A text longer than 128 KiB cannot be an argument
  ([execve(2)](https://man7.org/linux/man-pages/man2/execve.2.html),
  `MAX_ARG_STRLEN`), so the shell cannot start Claude Code with it.
- A line editor plugin that inserts a closing quote as a quote is typed
  breaks the command. Not checked.

## To verify by hand

- A resumed session gets the prompt that follows `--` as its first turn.
  Checked by the maintainer.
- A prompt with a quote and a backslash reaches Claude Code whole from
  zsh and from fish. Left to their first use, since the maintainer uses
  neither.

## Progress

- [x] Plan
- [x] The prompt setting
- [x] Checked by hand after a restart, by the maintainer
