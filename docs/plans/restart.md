# rappel restart

Status: done.

## Why

The maintainer moves from Guake to rappel for daily use, and develops
rappel in rappel. A build that `cargo xtask install-dev` installs runs only
after a restart. `systemctl --user restart` ends rappel with SIGTERM, which
writes no session, so a tab whose shell reports no directory comes back in
the one of the last hide. `rappel quit` from a tab ends the shell that
would start rappel again.

## What

1. `rappel restart` and the `Restart` method of rappel's name. The resident
   keeps its tabs as for a quit, asks first when a tab other than the one
   of the caller is busy, and exits with status 75 while it still owns its
   name. The user unit counts that status as a success and starts rappel
   again, hidden, with the tabs restored. When no rappel runs, `rappel
   restart` starts one hidden, through D-Bus activation.

## Decisions and their reasons

| Decision                                                                                                                          | Reason                                                                                                                                                                                                                                                                                  |
| --------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ask first only about busy tabs other than the caller's                                                                            | Chosen by the maintainer. The tab that runs `rappel restart` is busy with it                                                                                                                                                                                                            |
| Come back hidden                                                                                                                  | Chosen by the maintainer. The unit starts rappel with `--hidden`                                                                                                                                                                                                                        |
| Find the caller's tab from the process that the bus reports for the call and its terminal, not from a variable in the environment | Chosen by the maintainer. A variable goes stale in tmux started from another tab, and `sudo` and `env -i` drop it. The bus vouches for the process ([GetConnectionUnixProcessID](https://dbus.freedesktop.org/doc/dbus-specification.html#bus-messages-get-connection-unix-process-id)) |
| Exit with a status that the unit restarts on                                                                                      | systemd restarts a service whose main process exits with a status of `RestartForceExitStatus=`, whatever `Restart=` says ([service.c](https://github.com/systemd/systemd/blob/v262.1/src/core/service.c#L2420-L2450)), and only after rappel has written its session                    |
| Count status 75 as a success                                                                                                      | Otherwise systemd logs a warning, `Failed with result 'exit-code'`, at every restart ([service.c](https://github.com/systemd/systemd/blob/v262.1/src/core/service.c#L2506-L2519)), while `RestartForceExitStatus=` restarts a success too                                               |
| Keep the bus name until the process exits                                                                                         | systemd stops a `Type=dbus` service with SIGTERM when its name goes ([service.c](https://github.com/systemd/systemd/blob/v262.1/src/core/service.c#L5975-L5980)), which could end rappel before it exits with status 75                                                                 |
| Start rappel hidden when none runs                                                                                                | Chosen by the maintainer. After `cargo xtask install-dev && rappel restart` the new build runs either way, as `systemctl restart` starts a unit that does not run ([systemctl(1)](https://www.freedesktop.org/software/systemd/man/latest/systemctl.html#restart%20PATTERN%E2%80%A6))   |
| Status 75                                                                                                                         | rappel exits with no other status than 0 and 1                                                                                                                                                                                                                                          |

## Hidden behaviour changes

- From step 1, the log of a `Quit` reads "rappel got the command to end",
  with the request named.
- From step 1, a rappel that its user unit did not start, as one started
  from another terminal, ends on `rappel restart` with status 75, and
  nothing starts it again.
- From step 1, a resident from before this change answers `Restart` with
  `UnknownMethod`, so `rappel restart` fails until it is restarted once in
  another way.
- From step 1, `rappel` and `rappel toggle` fail with "the running rappel
  quit before it took the command" while rappel restarts, from its decision
  until it exits, because it keeps its name and answers every call with
  `ServiceUnknown`.

## Progress

- Step 1: merged (#250).
