# Mistakes, version and help on the command line

Status: done.

## Why

The maintainer asked for three changes to the command line after a day of
daily use:

- A mistake on the command line names itself in a plain line, such as
  `rappel: no such option: "--tabs"`. Until now rappel printed the text of
  the error kind, such as "the command line has an unknown option", and
  named the argument only in a log line.
- `rappel version` prints the version alone, and `rappel about` prints
  the lines of About that `rappel version` printed.
- `-h` and `--help` print the usage.

The maintainer wanted no hand-written error enum for the first, so
tighterror 0.0.25 added category types, whose variants carry fields
(r-bk/tighterror#59, r-bk/tighterror#61).

## What

1. **Plain errors.** rappel moves to tighterror 0.0.25. The `Args`
   category gets a category type, `ArgsError`, whose variants carry the
   wrong argument, and `Command::parse` returns it. `main` prints
   `rappel: `, its text and the usage on stderr, and exits with status 1.
   A file that `--config` names and that does not exist prints the same
   kind of line, `rappel: no such file: "<path>"`. The warnings that named
   the argument go.
2. **about and version.** `rappel about` prints what `rappel version`
   printed: the version, the commit, the build time and the copyright
   notice. `rappel version` prints the version alone, such as `0.4.0`.
3. **help.** `-h` or `--help` anywhere on the command line prints the
   usage on stdout and exits with status 0, before any other argument is
   checked.

Each step is a pull request, stacked on the one before. The changelog
records them with the next release, as it did for 0.4.0.

## Decisions and their reasons

| Decision                                                        | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Declare the shared crates.io dependencies once in the workspace | Asked by the maintainer once the move to tighterror 0.0.25 touched ten manifests. A crate adds the features that only it needs, so none asks for more than before ([workspace dependencies](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#inheriting-a-dependency-from-a-workspace)). The path dependencies on rappel's crates stay in each manifest: they carry no version, so the workspace would hold their path alone |
| Keep the hand-written parser                                    | Chosen by the maintainer. clap would exit with status 2 on a mistake ([`Error::exit_code`](https://docs.rs/clap/4.6.7/clap/error/struct.Error.html#method.exit_code)), and would change how a repeated flag and an option before a command read                                                                                                                                                                                                    |
| A category type for `Args`                                      | Chosen by the maintainer, over a hand-written error enum. tighterror generates the variants, their text and their conversions into `Error` and `ErrorKind`                                                                                                                                                                                                                                                                                         |
| Borrow the arguments, as `&'a OsStr`                            | The arguments live in `main` until it prints the error, so the error copies nothing                                                                                                                                                                                                                                                                                                                                                                |
| Show an argument with `{:?}`                                    | It quotes the argument and escapes a byte that is not UTF-8, as the argument comes from the system                                                                                                                                                                                                                                                                                                                                                 |
| Give the errors without an argument the text of their warning   | The warnings go, and they named the options, which the texts of the kinds did not: `--config needs the path of a file`, `--hidden and --window do not go together`, `config needs a command, such as defaults`                                                                                                                                                                                                                                     |
| Print a missing `--config` file in the same line                | Chosen by the maintainer. `Settings::load` finds it inside `start`, whose `Error` cannot carry the path, so `main` makes the line from the path of the command line                                                                                                                                                                                                                                                                                |
| Name the second directory of `terminfo install`                 | The first one is the directory it takes. The warning named the first                                                                                                                                                                                                                                                                                                                                                                               |
| `rappel version` prints `0.4.0` alone                           | Chosen by the maintainer, for scripts that compare versions                                                                                                                                                                                                                                                                                                                                                                                        |
| The usage of `--help` goes to stdout, status 0                  | The user asked for it, so it is output rather than an error, as clap prints it ([`Error::exit_code`](https://docs.rs/clap/4.6.7/clap/error/struct.Error.html#method.exit_code))                                                                                                                                                                                                                                                                    |

## Hidden behaviour changes

- Step 1: a mistake on the command line logs no warning, so the journal
  of a unit that starts rappel with a wrong argument gets the plain line
  alone. The texts of `NO_COMMAND`, `NO_VALUE` and `CONFLICTING_OPTIONS`
  change.
- Step 1: `Cargo.lock` moves codespan-reporting, which naga uses, to
  unicode-width 0.2, which cargo chose in the update of tighterror.
- Step 2: `rappel version` prints one line where it printed four, so a
  script that reads the commit from it has to call `rappel about`.
- Step 3: `rappel --help` succeeds and prints to stdout, where it failed
  with "no such option". `--config -h` asks for the usage rather than
  naming a file `-h`.

## Steps

1. `rbk-plain-errors`: `cargo: declare the shared crates.io dependencies
   once in the workspace`, `deps: move to tighterror 0.0.25`, the plain
   line, and this plan.
2. `rbk-about-command`: `rappel about` and the new `rappel version`.
3. `rbk-help-option`: `-h` and `--help`.
