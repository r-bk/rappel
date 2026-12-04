# Comments in the printed defaults

Status: in progress.

## Why

`rappel config defaults` prints every setting with its default, but not
what the setting does or which values it takes: only the changelog says
that. The maintainer wants the printed text to say in short what each
setting does, and to name every value of a setting that takes one of a
set, and the version of rappel that prints it (2026-12-04).

## What

One pull request, stacked on the one that adds `top` to the default
cards, since the comment of `cards` names it:

1. **docs: add the plan.**
2. **app: add a comment on every setting of the printed defaults.** A
   `//` comment above each setting of `DEFAULTS`, or above settings that
   go together, such as `width` and `height`, and a header that names
   the version of rappel and says where the file goes. The comment of a
   setting with choices names each one, quoted as the file writes it.
   The choices are the edge, the alignment, the color scheme, the 19
   palettes, the input method, the log levels, the cards, the look of
   the cards, the side of the panel and the modifiers of a key. The
   comment of a setting with a range states it. Every action has a
   default binding, so the comment of `keys` says that rather than list
   them. A blank line separates the settings, apart from those that
   share a comment.

Vision 15 and `crates/rappel/AGENTS.md` change with step 2.
`CHANGELOG.md` records the change.

## Decisions and their reasons

| Decision                                       | Reason                                                                                                                                                                                                                                 |
| ---------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The comment above the setting, not after it    | Most comments are longer than the room left on the line of the setting                                                                                                                                                                 |
| One comment for settings that go together      | `width` and `height`, the three `notify-on-status`, and `warning` and `critical` would repeat one sentence otherwise                                                                                                                   |
| A test compares the comments with the problems | A wrong value gets a problem that lists every choice, or states the range, from the table or the constant that reads it, also where that is private to another crate, so a new choice or range fails the test until its comment has it |
| A range as the problem states it               | So that the test finds it: `opacity` reads "from 0 to 1", as the problem of a wrong opacity does                                                                                                                                       |
| No list of the actions                         | Each one is bound below the comment, and a test checks that every action has a default binding                                                                                                                                         |

## Hidden behaviour changes

- The printed text starts with a comment rather than `appearance {`. It
  reads as the same settings.

## Progress

- [x] Plan
- [ ] The comments, with their tests
