# M9 Agents: the sequences that coding agents use

Status: planned.

## Why

The maintainer works in rappel with coding agents. A survey of what
Claude Code, Codex, Gemini CLI, opencode, Copilot CLI and Aider send to
the terminal (see Sources) found that rappel handles most of it, and that
five features they use are missing:

- palette queries, OSC 4
- alternate scroll, mode 1007
- pointer shapes, OSC 22
- program resume, OSC 7577
- kitty graphics, with the reports of the size in pixels

The maintainer wants all five, and iTerm2's inline images too. The
maintainer also wants to read the whole title of a tab that does not
fit, in a tooltip while the pointer rests on the tab.

M9 is done when each feature of the scope is in, with its tests.

## Sources

- Claude Code: its changelog only, since its source is closed.
- Codex ([openai/codex@4a7cc49a23][codex]), Gemini CLI
  ([google-gemini/gemini-cli@8ba1fdb293][gemini]), opencode
  ([anomalyco/opencode@70d9ee5f7a][opencode]) and its TUI library OpenTUI
  ([anomalyco/opentui@7a04471beb][opentui]), Ink, crossterm, Aider and
  prompt_toolkit: their source.
- Copilot CLI: its changelog only
  ([github/copilot-cli@cacfc26a2e][copilot]).
- Amp: its docs, which name no sequence.

[codex]: https://github.com/openai/codex/tree/4a7cc49a2350e06aed1fcda8125a043bc18ed36b
[gemini]: https://github.com/google-gemini/gemini-cli/tree/8ba1fdb293b6647f5f66a0a2fe91cb590d16b6f6
[opencode]: https://github.com/anomalyco/opencode/tree/70d9ee5f7a5d24dce63e8126c127a82f396f268a
[opentui]: https://github.com/anomalyco/opentui/tree/7a04471bebac0fb6be29cad2243a88d6d28690e3
[copilot]: https://github.com/github/copilot-cli/tree/cacfc26a2e3196a4ac29c713859a020c8b9de518

## What

Seven steps. Steps 1 and 7 are a pull request each, and steps 2 to 4
are one, each step in commits of its own. Step 5 is one pull request,
its plan included, and step 6 starts with a plan of its own, which
splits it into pull requests.

1. **docs: add the plan.** This file. Vision 21 adds M9 and moves kitty
   graphics from Later to it, and the standards table of
   `docs/sequences.md` lists what M9 plans.
2. **vt: support palette queries through OSC 4.** `OSC 4 ; c ; ? ST`,
   for c from 0 to 255, replies `OSC 4 ; c ; rgb:rrrr/gggg/bbbb` with the
   color that rappel draws for index c, ended as the query was, once the
   binary has set the colors, as OSC 10 and 11 do. A sequence may hold
   several pairs
   ([ctlseqs](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)),
   and each `?` gets a reply of its own, in order. Requests to change a
   color are dropped, as for OSC 10 and 11, and an index that is not a
   number from 0 to 255 ends the sequence. The binary hands `rappel-vt`
   the 16 named colors of the theme with the default ones.
   - OpenTUI decides whether a terminal answers color queries by sending
     `OSC 4 ; 0 ; ?`
     ([terminal-palette.ts](https://github.com/anomalyco/opentui/blob/7a04471bebac0fb6be29cad2243a88d6d28690e3/packages/core/src/lib/terminal-palette.ts#L266)),
     and opencode builds its `system` theme from the 16 colors it reads
     ([theme.tsx](https://github.com/anomalyco/opencode/blob/70d9ee5f7a5d24dce63e8126c127a82f396f268a/packages/tui/src/context/theme.tsx#L229)).
3. **vt: support alternate scroll through mode 1007.** The mode is set by
   default, which keeps what rappel does today: on the alternate screen,
   without a mouse mode, a step of the wheel sends three Up or Down keys.
   While it is reset, the wheel sends nothing there. DECRQM reports it,
   XTSAVE and XTRESTORE keep it, and RIS sets it again.
   - Codex asks for it with DECRQM at start and keeps what it found
     ([terminal_probe.rs](https://github.com/openai/codex/blob/4a7cc49a2350e06aed1fcda8125a043bc18ed36b/codex-rs/tui/src/terminal_capabilities/terminal_probe.rs#L358-L359),
     [tui.rs](https://github.com/openai/codex/blob/4a7cc49a2350e06aed1fcda8125a043bc18ed36b/codex-rs/tui/src/tui.rs#L570-L575)),
     and crossterm offers the mode to every program built on it.
4. **Pointer shapes, OSC 22.** One pull request: `rappel-vt` keeps the
   stacks and answers the queries, and the binary shows the shape. It
   follows kitty's protocol
   ([pointer shapes](https://sw.kovidgoyal.net/kitty/pointer-shapes/)):
   set, push, pop and query, one stack of shapes for each screen, and RIS
   empties both. rappel shows a shape through cursor-shape-v1
   ([protocol](https://wayland.app/protocols/cursor-shape-v1)), which it
   already uses (vision 8.1), while the pointer is over the cells of the
   tab. A name that cursor-shape-v1 lacks is ignored, and a query of it
   replies 0. The shape takes the place of the text cursor and of the
   arrow that shows while a program takes the mouse, and the hand over a
   link while Ctrl is held takes the place of the shape.
   - OpenTUI offers it to its programs
     ([ansi.zig](https://github.com/anomalyco/opentui/blob/7a04471bebac0fb6be29cad2243a88d6d28690e3/packages/native/src/ansi.zig#L305-L318)).
     Codex sends it only to kitty and Ghostty, which it knows by name
     ([link_pointer.rs](https://github.com/openai/codex/blob/4a7cc49a2350e06aed1fcda8125a043bc18ed36b/codex-rs/tui/src/tui/link_pointer.rs#L82-L102)).
5. **Program resume, OSC 7577.** Planned in `docs/plans/program-resume.md`.
   The Program Resume Protocol, revision 0.6 of 2026-12-01
   ([spec](https://www.superlogical.com/rex/docs/build/program-resume)),
   comes from the author of the Program Status Protocol that rappel
   follows (`docs/plans/program-status.md`). A program reports the
   command that resumes it, signed with a token that the terminal puts
   in the environment of the shell, and the terminal may run that
   command again after it restarts. rappel restores its tabs after a
   restart (vision 16), so a restored tab can resume the program that
   ran in it.
   - Copilot CLI resumes its sessions in terminals that support it
     ([changelog](https://github.com/github/copilot-cli/blob/cacfc26a2e3196a4ac29c713859a020c8b9de518/changelog.md?plain=1#L111)).
     Claude Code names no OSC 7577 in its changelog, so the resume of
     Claude Code sessions (`docs/plans/resume-after-restart.md`) stays.
   - Its plan answers how a restored tab runs the command, since the
     spec forbids building shell text from it, unlike the typed
     `claude --resume`; the setting, and whether rappel asks before it
     runs a command; and the SHA-256 of the signature, which needs a
     new dependency.
6. **Images.** First `docs/plans/images.md`. The kitty graphics
   protocol and iTerm2's inline images, with `CSI 14 t` and `CSI 16 t`
   and the size in pixels in the window size of the PTY, which rappel
   leaves at 0 today (`winsize` in `crates/rappel-pty/src/shell.rs`),
   since programs size their images from them. iTerm2's protocol sends
   a whole file in base64 in `OSC 1337 ; File=`, or in parts from
   iTerm2 3.5 on
   ([images](https://iterm2.com/documentation-images.html)).
   - OpenTUI asks whether the terminal supports kitty graphics
     ([ansi.zig](https://github.com/anomalyco/opentui/blob/7a04471bebac0fb6be29cad2243a88d6d28690e3/packages/native/src/ansi.zig#L349)),
     so opencode would draw images in rappel. Codex chooses by the name
     of the terminal
     ([images.rs](https://github.com/openai/codex/blob/4a7cc49a2350e06aed1fcda8125a043bc18ed36b/codex-rs/tui/src/terminal_capabilities/images.rs#L102)).
     The changelogs of Claude Code, for the `Image` of a mod
     ([CHANGELOG.md](https://github.com/anthropics/claude-code/blob/2bc9f90a9b120b87be901fc32c371b59728655ce/CHANGELOG.md?plain=1#L3476)),
     and of Copilot CLI do not say how they choose.
   - No agent in the survey is known to send iTerm2's protocol. Claude
     Code's changelog says that the `Image` of a mod draws in iTerm2 3.5
     and later (2.1.305), but not through which protocol, and iTerm2
     supports kitty graphics too
     ([images](https://iterm2.com/documentation-images.html)).
7. **app: show the whole title of a cut tab in a tooltip.** A title
   that does not fit its tab is cut short and fades out over its last
   18 px (`crates/rappel-ui/AGENTS.md`). While the pointer rests on such
   a tab, a tooltip shows its whole title, without a key. `TooltipView`
   lays it out, as it lays out the URI of a link while Ctrl is held over
   it (`links.rs`), below the pointer or above it where there is no room
   below, and measures no more of the title than its 12 lines hold.
   - As in GTK, the tooltip shows once the pointer has rested 500 ms on
     the tab, and while one shows, or for 500 ms after it hid, the
     tooltip of the next tab shows after 60 ms
     ([delays](https://github.com/GNOME/gtk/blob/4.24.1/gtk/gtktooltip.c#L71-L73),
     [browse mode](https://github.com/GNOME/gtk/blob/4.24.1/gtk/gtktooltip.c#L757-L833)).
     Each motion before it shows starts the wait again, and it stays
     where it showed while the pointer moves on its tab.
   - It hides when the pointer leaves the tab, at a press of a button or
     a key and at a scroll, as in GTK
     ([events](https://github.com/GNOME/gtk/blob/4.24.1/gtk/gtktooltip.c#L965-L970)),
     while a tab is held, when a popup opens and when the band hides.
     After a hide, only a motion of the pointer starts the wait again.
   - Whenever the tab bar changes, the tab under the pointer is looked
     up again, so that a tab that closes, opens or moves under a still
     pointer never leaves the title of another tab in the tooltip. A
     title that changes while it shows changes in it, and it hides when
     the new title fits.

Steps 2 to 6 update `docs/sequences.md`, its standards summary, its
index by standard and its conflicts included. The vision and the
`AGENTS.md` of each crate change with the step that changes what they
describe, and `CHANGELOG.md` records each feature.

## Decisions and their reasons

| Decision                                                  | Reason                                                                                                                                                          |
| --------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| One milestone for the features                            | The maintainer chose all five after the survey, and added iTerm2's inline images                                                                                |
| Steps 2 to 4 before 5 and 6                               | They need no plan of their own, unlike steps 5 and 6                                                                                                            |
| Steps 2 to 4 in one pull request                          | The maintainer asked for them together                                                                                                                          |
| Step 7 before the others                                  | The maintainer asked for it first                                                                                                                               |
| OSC 4 drops requests to change a color                    | One rule for every color request: OSC 10 and 11 drop them too                                                                                                   |
| Mode 1007 set by default                                  | It keeps what rappel does today, although xterm's `alternateScroll` resource defaults to false ([xterm](https://invisible-island.net/xterm/manpage/xterm.html)) |
| OSC 22 although Codex sends it only to terminals it knows | OpenTUI offers it to every program, and the maintainer wants all five                                                                                           |
| An OSC 22 set replaces the top of the stack               | kitty's protocol leaves it open; OpenTUI and Codex set and reset only, as for xterm's OSC 22                                                                    |
| An empty OSC 22 name empties the stack                    | kitty's protocol resets the pointer with it, and leaves the stack open                                                                                          |
| A stack of 16 shapes                                      | The least that kitty's protocol allows                                                                                                                          |
| The resume of Claude Code sessions stays                  | Claude Code does not send OSC 7577                                                                                                                              |
| Step 5 in one pull request with its plan                  | The maintainer asked for it                                                                                                                                     |
| Kitty graphics and iTerm2's images in one step            | Both draw an image into the cells, so one plan covers what they share                                                                                           |
| No `TERM_PROGRAM`                                         | No agent in the survey knows the name rappel, so it would turn nothing on                                                                                       |
| The tooltips of tabs in M9                                | The maintainer asked to add them to this plan                                                                                                                   |
| A tooltip only for a title that is cut                    | A title that fits shows whole already                                                                                                                           |
| The tooltip of a tab without Ctrl                         | The maintainer asked for it while the pointer rests on the tab                                                                                                  |
| GTK's delays                                              | Tooltips then show after the same waits as in the GTK apps of the desktop                                                                                       |
| No tooltip in the tab list                                | The list is a popup, and the band shows one popup at a time (`docs/rendering.md`)                                                                               |

## Hidden behaviour changes

- Step 2: a program that sends OSC 4 queries gets replies. OpenTUI then
  counts rappel as a terminal that answers color queries, so opencode
  may look different in rappel.
- Step 3: DECRQM of mode 1007 reports it set, where it reported an
  unknown mode. A program that resets it stops the keys of the wheel,
  which until now always came.
- Step 4: a program can change the pointer over the cells of its tab,
  and a shape that it leaves set stays over the cells of its screen until
  RIS.
- Steps 5 and 6: their plans list them.
- Step 7: a tooltip of a tab can cover rows of the terminal next to the
  tab bar while it shows.

## Limits

Some agents turn on features that rappel has only in terminals that they
know by name, so in rappel they leave them off. M9 does not change that,
since only the agents can:

| Agent       | Off in rappel                                                                                |
| ----------- | -------------------------------------------------------------------------------------------- |
| Claude Code | synchronized output, the OSC 9;4 progress, OSC 8 links, strikethrough, desktop notifications |
| Codex       | OSC 9 notifications, link text without the URL, mode 2031, OSC 22                            |
| opencode    | OSC 8 links                                                                                  |

Claude Code reads `CLAUDE_CODE_FORCE_SYNC_OUTPUT`, `FORCE_HYPERLINK`
and `CLAUDE_CODE_FORCE_STRIKETHROUGH` to turn on synchronized output,
links and strikethrough.

Not planned, from the same survey: OSC 99 notifications, OSC 66 text
sizes, mode 1016 mouse reports in pixels, sixel, and OSC 12 and 112 for
the color of the cursor. The maintainer chose the features above.

A title longer than 12 lines of 480 px is cut again at the end of the
last line of its tooltip, as a long URI is.

## Progress

- [x] Plan
- [x] Palette queries
- [x] Alternate scroll
- [x] Pointer shapes
- [ ] Program resume
- [ ] Images
- [x] Tab tooltips
