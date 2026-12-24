# A switch for the system monitor

Status: done.

## Why

The maintainer asked for a setting that turns the system monitor off,
with the thread that samples for it (2026-12-04). Until now rappel
started that thread whatever the settings said. A thread that waits
costs no CPU, but a user who never opens the panel has no reason to run
it.

## What

One pull request, then the release:

1. **docs: add the plan of the switch of the system monitor.**
2. **app: add a setting that turns the system monitor off.** `enabled`
   in the `system-monitor` group, `#true` by default until step 4. With
   `#false` rappel starts no thread for the panel, the panel does not
   show, whatever `show` says, and `toggle-system-monitor` does nothing.
   A reload that turns it off hides the panel with its list and stops the
   thread. One that turns it on starts the thread and shows the panel as
   `show` says, as at start. `SystemMonitor` takes a function that makes
   a sampler, rather than a sampler, so that it can start the thread
   again. `rappel config defaults` prints the setting with its comment.
   Vision 7 and 13, `docs/rendering.md`, `docs/keyboard.md` and
   `crates/rappel/AGENTS.md` change with it.
3. **changelog: record the switch of the system monitor.**

Then **changelog: seal 0.11.1**, in a pull request of its own, stacked
on the first, and the tag `0.11.1` on it, as the maintainer asked.

Later, on its own:

4. **app: turn the system monitor off by default.** The maintainer asked
   that `enabled` be `#false` by default (2026-12-24), so that
   `Ctrl+Shift+M` does nothing until the user turns the panel on.
5. **app: show an enabled system monitor at start by default.** `show` is
   `#true` by default, as the maintainer asked (2026-12-24), so that
   `enabled #true` alone brings the panel up.

## Decisions and their reasons

| Decision                                         | Reason                                                                                              |
| ------------------------------------------------ | --------------------------------------------------------------------------------------------------- |
| `enabled` inside `system-monitor`                | The group holds every setting of the panel (vision 15); `show` only picks whether it shows at start |
| A reload starts and stops the thread             | Every setting applies live (vision 15), and a reload of `restore-tabs` starts and stops its thread  |
| `show` applies again once the panel is turned on | A reload applies as at start                                                                        |
| The key stays bound while the panel is off       | A binding does not depend on another setting, and `unbind` gives the key to the shell               |
| The thread starts with rappel while on           | The maintainer asked for a switch, not for a later start                                            |

## Hidden behaviour changes

- Step 4: an upgrade turns the panel off for every user whose file does
  not set `enabled`, also when it sets `show #true` or other settings of
  the group. rappel logs nothing about it; the changelog says so.
- Step 4: `Ctrl+Shift+M` stays bound while the panel is off, so by default
  it neither shows the panel nor reaches the program in the terminal.
- Step 5: a user whose file sets `enabled #true` without `show` sees the
  panel at start after an upgrade.
- A reload that turns the panel off waits for the thread to end, which
  finishes its sample first, a scan of the programs included.

## Progress

- [x] Plan
- [x] The setting
- [x] Changelog
- [x] Off by default
- [x] Shown at start once enabled
