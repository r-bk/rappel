# The command line with clap, and a command that stays

Status: done.

## Why

The maintainer asked for:

- a framework for how rappel's commands are implemented, so that a new
  command has a known shape rather than a new branch of a hand-written
  parser;
- the look and feel of the command line that the Rust ecosystem accepts:
  clap's help, errors, suggestions and conventions;
- one command that stays running, which the systemd unit uses, so that
  every other command returns at once. Window mode becomes an option of
  that command.

`command-line.md` kept the hand-written parser for 0.5.0, for clap's
status 2, its rule for repeated options and options before a command. The
maintainer now takes clap's look and feel on purpose, these included.

## What

1. **clap.** clap parses the command line from the derive types in
   `args.rs`, with today's commands and options. A command is a variant
   of `args::Command` with its `about`, an arm of the one match in
   `main`, and its tests. clap prints its help and its errors, and
   `main` exits with status 2 on a mistake and with 0 after the help or
   the version. A file that `--config` names and that does not exist is
   still found by `Settings::load`, and `main` prints it as clap prints a
   wrong value. tighterror needs no change: clap's errors never become a
   rappel `Error`, so the category type of `Args` and its errors about
   arguments go.
2. **rappel run.** `rappel run` takes the D-Bus name and runs the band,
   hidden, until it quits or restarts, as `rappel --hidden` does now, and
   `rappel run --window` is window mode. `--config` moves to `run`.
   `rappel show` asks the running rappel to show the band, as `rappel`
   does now, and `rappel toggle` keeps asking it to toggle; with no
   rappel running and none that the session bus starts, both fail. Plain
   `rappel` prints the help. The user unit and the D-Bus service file run
   `rappel run`, and the desktop file runs `rappel show`. The main loop
   of a hidden start sees the band as hidden from its first turn, as
   `rappel show` right after `rappel run` showed in the harness: until
   now a show before that turn left the top-bar icon offering Show, and
   no tab that printed while hidden was marked on the next show after a
   hide.

Each step is a pull request, the second stacked on the first. The
changelog records them with the next release.

## Decisions and their reasons

| Decision                                         | Reason                                                                                                                                                                                                                                                                                                                                                   |
| ------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| clap with `derive` and its default features      | The derive types are the framework of the commands. The default features bring the colors, the suggestions and the usage in errors of clap's look and feel ([features](https://docs.rs/crate/clap/4.6.7/features))                                                                                                                                       |
| Help texts in `about` and `help` attributes      | AGENTS.md forbids doc comments, which derive would otherwise read as help                                                                                                                                                                                                                                                                                |
| Help texts are short phrases without punctuation | Chosen by the maintainer, so that they read simply. A text that lists what a command prints, such as the one of `about`, would grow with it                                                                                                                                                                                                              |
| `Cli::try_parse` and the status chosen by `main` | `parse` and `Error::exit` exit the process themselves ([Error::exit](https://docs.rs/clap/4.6.7/clap/error/struct.Error.html#method.exit)). `main` keeps one way out, and `use_stderr` tells a mistake from the help and the version                                                                                                                     |
| Status 2 on a mistake                            | clap's status for a mistake ([Error::exit_code](https://docs.rs/clap/4.6.7/clap/error/struct.Error.html#method.exit_code)), part of the look and feel asked for                                                                                                                                                                                          |
| clap's rule for repeated options                 | Chosen by the maintainer: an option given twice is a mistake, rather than the last one winning through `args_override_self` ([Command::args_override_self](https://docs.rs/clap/4.6.7/clap/struct.Command.html#method.args_override_self))                                                                                                               |
| `args_conflicts_with_subcommands`                | Step 1: `--hidden`, `--window` and the `--config` of a start mean nothing to another command, so `rappel --hidden quit` stays a mistake ([Command::args_conflicts_with_subcommands](https://docs.rs/clap/4.6.7/clap/struct.Command.html#method.args_conflicts_with_subcommands)). Step 2 leaves `Cli` with no options of its own                         |
| `-V` and `--version`                             | clap's flags, which print `rappel` and the version as most programs do. `rappel version` keeps printing the version alone for scripts                                                                                                                                                                                                                    |
| A missing `--config` file printed through clap   | `Command::error` formats it like clap's other errors ([Command::error](https://docs.rs/clap/4.6.7/clap/struct.Command.html#method.error)), while `Settings::load` stays the only place that looks for the file                                                                                                                                           |
| clap in `crates/rappel/Cargo.toml`               | Only the binary depends on it. divan's clap, of a dev-dependency, already locks the version that rappel takes                                                                                                                                                                                                                                            |
| `rappel run`, not `serve`                        | Chosen by the maintainer: `serve --window` reads badly. In other terminals `start` or `run` with a program runs that program ([wezterm start](https://wezterm.org/cli/start.html)), so a later command that opens a tab with a program takes another name                                                                                                |
| Plain `rappel` prints the help                   | Chosen by the maintainer: it talks to no running rappel. clap's `arg_required_else_help` ([Command::arg_required_else_help](https://docs.rs/clap/4.6.7/clap/struct.Command.html#method.arg_required_else_help)) prints the help before any other check ([validator.rs](https://docs.rs/clap_builder/4.6.7/src/clap_builder/parser/validator.rs.html#29)) |
| The category type rule of AGENTS.md stays        | It holds for any value that the user gives; only its example named the command line                                                                                                                                                                                                                                                                      |

## Hidden behaviour changes

Step 1:

- A mistake prints clap's error, such as
  `error: unexpected argument '--tabs' found`, a tip when one applies,
  the usage and `For more information, try '--help'.`, and exits with
  status 2. Until now rappel printed `rappel: no such option: "--tabs"`
  and the whole usage, and exited with 1.
- `rappel tabs` is an unknown command rather than an unknown option, and
  a misspelled command gets a suggestion, such as `toggle` for `toggel`.
- `-h` and `--help` print clap's help. After a command they print the
  help of that command, and after a mistake the mistake comes first.
  `rappel help [<command>]` is new.
- `--config -h` is a `--config` without its path, where it printed the
  usage. So is a path that starts with a single `-`, such as
  `--config -a.kdl`, which named a file until now.
- An option given twice, such as `--config a.kdl --config b.kdl` or
  `--hidden --hidden`, is a mistake. Until now the last `--config` won.
- `--config=<path>` names the file too.
- An empty path, such as `--config ""` or `terminfo install ""`, is a
  mistake: `error: a value is required for '--config <PATH>' but none was
  supplied`, with status 2. Until now it failed later, with status 1.
- `rappel config` alone prints the help of `config` on stderr with status
  2, where it printed a line and the usage.
- `rappel terminfo install -` installs the entry in a directory named
  `-`, which clap takes as a value. Until now it was an unknown option.
- A missing `--config` file prints
  `error: invalid value '<path>' for '--config <PATH>': no such file` and
  the usage, with status 2.
- A wrong argument that is not UTF-8 shows its byte as U+FFFD, since clap
  keeps it as a lossy `String`, and one with a control character shows it
  as it is, where `{:?}` escaped it.
- On a terminal, the help and the errors are colored.
- The binary builds clap's builder and derive, anstream with its helpers,
  and strsim.

Step 2:

- Plain `rappel` prints the help on stderr with status 2 and shows no
  band. A script or a GNOME custom shortcut that runs `rappel` to show
  the band has to run `rappel show`.
- Only `rappel run` stays running: `show` and `toggle` with no rappel
  that the bus starts fail rather than starting the band in the
  foreground.
- `--hidden`, `--window` and the `--config` of `show` and `toggle` are
  mistakes. A user unit from 0.5.0 that passes `--hidden` fails until
  `cargo xtask install-dev` installs the new one.
- `rappel run` takes no activation token from its environment, since its
  band starts hidden; the token of a launch comes with `rappel show`, and
  the running rappel activates the band's new window with it.
- A `show` or `toggle` that a quitting or restarting rappel takes in
  fails with `NOT_STARTED`, where it started a new rappel or failed with
  `RESIDENT_GONE`, which goes (`dropdown.md`, the row on `NoReply`).
- Two `rappel run` at once leave one, and the other exits with success.
  Until now two plain `rappel` at once left one band that showed, since
  the second forwarded its show to the first. A `rappel run --config`
  that finds another rappel warns that it ignores the file, as a
  forwarded command did.
- `measure` times rappel from `rappel run` to the first frame after
  `rappel show`, which takes the start of a second process, so its
  start-up numbers do not compare with earlier runs, such as those of
  `docs/plans/terminal.md`.

## Steps

1. `rbk-clap`: `app: parse the command line with clap`, and
   `docs: add the plan of the move to clap`.
2. `rbk-run`: `app: start the main loop of a hidden start with the band
   hidden`, and `app: add the run and show commands` with the user unit,
   the D-Bus service file, the desktop file, `measure`, the tests and the
   docs.
