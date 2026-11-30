# Bell notification

Status: done.

## Why

A bell that a tab rings while rappel is hidden posts a desktop
notification titled after the tab, whose body says only "The bell rang"
(vision 5.5). The maintainer asked that it name the program that rang,
and that users can turn it off.

## What

1. **app: the program that rang.** The title stays the name of the tab,
   and the body names the leader of the foreground group of the tab as
   the program that rang: "claude rang the bell", or the shell at its
   prompt. rappel looks through sudo to the program it runs as its only
   child, so `sudo vim` gives "vim rang the bell". run0, and a sudo whose
   program rappel cannot find, are named as what runs: "The bell rang
   while run0 runs". A program that rappel cannot read gives "The bell
   rang".
2. **app: `notify-on-bell #false`** turns the notification off. A bell
   while rappel is hidden then only marks the tab.

## Decisions and their reasons

| Decision                                                        | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| --------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Name the tab and the program that rang alone                    | The maintainer wants those two: the name of the tab in the title, the program in the body                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Name the program in the foreground as the one that rang         | The terminal does not record which process writes a bell, so rappel can only guess. The maintainer chose to state the guess, and the program in the foreground is the one the user deals with                                                                                                                                                                                                                                                                                                                                                   |
| Take the leader of the foreground group, shells included        | tmux, or a shell started from the shell, is the program then. The question before closing a busy tab leaves shells out (`crates/rappel/src/busy.rs`), which would name the shell of the tab instead. At the prompt the leader is the shell, so the body always names a program                                                                                                                                                                                                                                                                  |
| Read the name from `/proc/<pid>/comm`                           | The kernel sets it from the file that runs, so a program that fills its command line with anything, as `exec -a` does, cannot carry its arguments into the notification                                                                                                                                                                                                                                                                                                                                                                         |
| Look through sudo alone                                         | sudo runs its command as its child, or as the child of a second sudo with `use_pty`, so its own name says nothing of the program. doas and pkexec replace themselves with the program ([doas.c](https://github.com/Duncaen/OpenDoas/blob/b96106b7e34ac591ae78b1684e9be3a265122463/doas.c#L425), [pkexec.c](https://github.com/polkit-org/polkit/blob/a0c22e2a476f1252eb1d392d1e39360c6956cfbb/src/programs/pkexec.c#L1150)), so the kernel names them after it. The kernel lists the children of a process in `/proc/<pid>/task/<pid>/children` |
| Name run0, and a sudo whose program is not found, as what runs  | rappel names a program as the one that rang only once it found one, as the maintainer chose. The service manager runs the command of run0, which is no child of it ([run0](https://www.freedesktop.org/software/systemd/man/latest/run0.html))                                                                                                                                                                                                                                                                                                  |
| Name the program alone, without its arguments                   | A notification can show on the lock screen, and arguments may hold secrets                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Leave out the place of the tab and its id                       | Users never look for a tab by its place, as the maintainer said, and rappel shows the id nowhere. The id is the id of the notification, which a click uses to find the tab                                                                                                                                                                                                                                                                                                                                                                      |
| Leave out the text on the screen                                | What programs print may hold secrets too                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Read the program at each bell, before the pace of notifications | Two reads of `/proc` per bell, a third under sudo, cost little beside the read of the output that brought the bell                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Keep the mark on the tab when the setting is off                | The tab still shows that it rang once rappel shows. Any output marks a hidden tab as rappel shows, so no test tells the mark of the bell apart; the mark is set before the setting is looked at                                                                                                                                                                                                                                                                                                                                                 |
| Call the setting `notify-on-bell`, on by default                | Chosen by the maintainer; on keeps the behaviour of 0.3.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

## Hidden behaviour changes

- Step 1: each bell while rappel is hidden reads `/proc` for the leader
  of the foreground group of the tab and its name, and for the children
  of sudo. The terminal keeps only the newest event of each kind until
  rappel takes them, so a program that rings in a loop causes one read
  per batch of output.
- Step 1: the name of the program shows wherever GNOME shows
  notifications, the lock screen included.

## Progress

- Steps 1 and 2: #259.
