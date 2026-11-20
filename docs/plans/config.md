# Config: the appearance group and the log level

Status: done.

## Why

Until now every setting of `config.kdl` stood at the top level: the
placement, the opacity, the themes and the font, which are about the look,
and `hide-on-focus-loss`. The maintainer wants the settings of the look
grouped under `appearance`, so that settings of other kinds stand apart.
The first new one is the log level, which vision 16.1 has the file set as
`RAPPEL_LOG` does.

## What

One pull request, stacked on step 8 of the look plan:

1. **`rappel-config`: values that the caller parses.** `Value::parsed`
   reads a string that the caller's parser accepts, and reports any other
   value at its place as the typed readers do, since only a crate that
   depends on tracing-subscriber can check one of its filters.
2. **`rappel`: the appearance group.** The placement, the opacity, the
   themes and the font move into `appearance`, and `hide-on-focus-loss`
   stays at the top level. `rappel config defaults` prints the new layout,
   and vision 15 records the rule.

   ```kdl
   appearance {
       placement {
           edge "top"
           ...
       }
       opacity 1.0
       theme light="gnome-light" dark="gnome-dark"
       /-font {
           family "Adwaita Mono"
           size 11
       }
   }
   hide-on-focus-loss #true
   log-level "warn"
   ```

3. **`rappel`: the log level.** `log-level` at the top level takes a level,
   such as `info`, or a filter in which every part names a level, such as
   `warn,rappel_render=debug`. `RAPPEL_LOG` wins whenever it is set, and
   one that does not parse still gives `warn`, as before.
   - The command line logs its problems before it names the file, so the
     logs start with a filter that can be swapped, and `Settings::load`
     swaps it once it has read the file, before it logs the file and its
     problems.
   - The swap raises the level of the `log` crate too
     ([reload.rs](https://github.com/tokio-rs/tracing/blob/tracing-subscriber-0.3.23/tracing-subscriber/src/reload.rs#L321-L328)),
     so wgpu, which logs through it, follows.
   - A part without a level, such as `verbose`, is a problem of the file:
     tracing-subscriber takes such a word for the name of a crate, at every
     level
     ([directive.rs](https://github.com/tokio-rs/tracing/blob/tracing-subscriber-0.3.23/tracing-subscriber/src/filter/env/directive.rs#L213-L220)),
     which hides every other log. So is a part with an empty level, as in
     `rappel=`.
   - Each part is checked as a directive rather than by building a filter,
     since building one prints a warning for every level that a release
     build compiles out
     ([builder.rs](https://github.com/tokio-rs/tracing/blob/tracing-subscriber-0.3.23/tracing-subscriber/src/filter/env/builder.rs#L242-L319)),
     and the swap builds it again.
   - A CLI test starts window mode without a compositor at `info` and at
     `error`, with `RAPPEL_LOG` set, and with a `RAPPEL_LOG` that does not
     parse.

## Decisions and their reasons

| Decision                                                  | Reason                                                                                |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `hide-on-focus-loss` stays at the top level               | Chosen by the maintainer: it decides when the band hides, not how it looks            |
| `log-level` is one top-level setting, a level or a filter | Chosen by the maintainer, as vision 16.1 has the file do what `RAPPEL_LOG` does       |
| `RAPPEL_LOG` wins over `log-level`                        | Chosen by the maintainer, so that one run can be debugged without editing the file    |
| Only the process that reads the file follows `log-level`  | Forwarded commands read no file (`crates/rappel/AGENTS.md`), and this keeps that rule |
| rappel reads no setting of the look at the top level      | rappel has no release yet, so no `config.kdl` in the old layout has to keep working   |

## Hidden behaviour changes

- The placement, the opacity, the themes and the font at the top level of
  `config.kdl` are no longer read: each one gets the warning that it is
  not a setting, and keeps its default. Moving them into
  `appearance { ... }`, as `rappel config defaults` prints them, brings
  them back.
- `rappel config defaults` prints the `appearance` group and
  `log-level "warn"`.
- The info line that names the config file comes once the file is read,
  at the level that the file sets. A file at the XDG path that does not
  exist or cannot be read is named at the level of the start, as before.
- `log-level "error"` or `"off"` hides the warnings about `config.kdl`
  too.

## Progress

- [x] Values that the caller parses
- [x] The appearance group
- [x] The log level
