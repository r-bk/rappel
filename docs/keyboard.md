# How rappel reads the keyboard

This guide is for readers new to keyboard input. It follows a key from the
keyboard to the bytes that a program in the terminal reads, and names the
crate and the code that does each step. It covers Linux with GNOME, and
says where KDE Plasma differs. The decisions behind each step, and
their sources, are in the decision table of `docs/plans/terminal.md`, and
the bytes that each key sends are listed in `docs/sequences.md`; the guide
points to both. `docs/rendering.md` tells the other half: how rappel draws.

rappel is in milestone M3 (vision 21). Today a key goes to the shell that
runs in the band, or in the window of `rappel run --window`, and the terminal
plan, `docs/plans/terminal.md`, brings
the rest of the milestone; "plan step" below means a step of that plan.
Where a part is not built yet, the guide says so.

## The path in one picture

```mermaid
flowchart LR
    keyboard["keyboard"]
    kernel["Linux kernel"]
    gnome["GNOME Shell<br/>libinput, xkbcommon"]
    ibus["IBus<br/>the input method"]
    linux["rappel-linux<br/>xkbcommon"]
    main["rappel main loop"]
    vt["rappel-vt<br/>the encoding"]
    program["the shell"]
    keyboard -->|a key goes down| kernel
    kernel -->|key code| gnome
    gnome -->|"keymap, keys, modifiers<br/>over Wayland"| linux
    gnome <-->|"each key, while<br/>text input is on"| ibus
    gnome -->|"preedit, text<br/>over Wayland"| linux
    linux -->|KeyEvent| main
    main -->|KeyEvent| vt
    vt -->|bytes| main
    main -->|bytes, through the PTY| program
```

| Part                       | Done by                               | What comes out                                     |
| -------------------------- | ------------------------------------- | -------------------------------------------------- |
| 1. Read the key            | the kernel and GNOME Shell            | a key code                                         |
| 2. Describe the keys       | GNOME Shell, over Wayland             | the keymap                                         |
| 3. Keep the state          | GNOME Shell, copied by `rappel-linux` | the layout and the modifiers in use                |
| 4. Find what the key means | `rappel-linux`                        | a `KeyEvent`: the key, its text and its modifiers  |
| 5. Compose                 | `rappel-linux`                        | one character from a dead key and the key after it |
| 6. Repeat                  | GNOME Shell, or `rappel-linux`        | the repeats of a held key                          |
| 7. Encode                  | `rappel-vt`                           | the bytes that the program reads                   |
| 8. Input methods           | IBus, through GNOME Shell             | a preedit and text, in place of the keys it takes  |

## Words used here

| Word             | Meaning                                                                                                                                                          |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| key code         | the number of a key, from the kernel. It names the place of the key, not what is printed on it                                                                   |
| keymap           | a text that says what each key gives in each layout and level, which keys are modifiers, and which modifiers pick which level                                    |
| XKB              | the X Keyboard Extension. Its keymaps describe keyboards on Wayland too                                                                                          |
| xkbcommon        | the library that compiles XKB keymaps and keeps the state of a keyboard. GNOME Shell and rappel both use it                                                      |
| layout           | one arrangement of characters on the keys, such as US or German. A keymap can hold several, which XKB calls groups                                               |
| keysym           | a number that names what a key gives: a character such as `a`, or a function such as `Left` or `Escape`                                                          |
| level            | one of the keysyms of a key in a layout. The modifiers held pick it: the 2 key of a US layout gives 2 at the first level, and @ at the second, with Shift        |
| modifier         | a key held to change what other keys give or mean, such as Shift, Ctrl, Alt or Super. Caps Lock and Num Lock are modifiers that stay on after a press: they lock |
| real modifier    | one of the eight modifier bits of XKB: Shift, Lock, Control, and Mod1 to Mod5                                                                                    |
| virtual modifier | a modifier with a name, such as Alt, Super or NumLock, which the keymap puts on real modifiers                                                                   |
| dead key         | a key that types nothing itself but changes the key after it, such as an acute accent that turns e into e with an acute, U+00E9                                  |
| compose          | joining a sequence of keys into one character, as a dead key does                                                                                                |
| focus            | the window that gets the keys. GNOME gives it to one window at a time                                                                                            |
| seat             | a group of keyboards, pointers and touch devices, with one keyboard focus and one pointer focus, as Wayland defines it                                           |
| escape sequence  | bytes that start with `ESC` (0x1b) and carry a message, such as which key was pressed                                                                            |
| CSI, SS3         | the two starts of the escape sequences of keys: `ESC [` and `ESC O`                                                                                              |
| PTY              | the pseudo-terminal that joins rappel and the shell. What rappel writes to it, the shell reads as typed                                                          |

Sources for the words of XKB: the documentation of
[key codes](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L85-L113),
[keysyms](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L116-L153),
[layouts](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L156-L183),
[levels](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L188-L199),
[modifiers](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L202-L226)
and [compose](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon-compose.h#L29-L61)
in libxkbcommon, the real modifiers in the `modifier_map` lines of
xkeyboard-config's
[pc symbols](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/pc#L29-L56),
and the [seat](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2004-L2010)
of the Wayland protocol.

## GNOME Shell and rappel

rappel never reads a keyboard device. GNOME Shell does, and passes the keys
to the window that has the focus, over the Wayland connection, through a
`wl_keyboard` object
([wl_keyboard](https://wayland.app/protocols/wayland#wl_keyboard)).

What GNOME Shell does for rappel:

- **It reads the keyboards.** Mutter, the library GNOME Shell is built on,
  reads them through libinput
  ([meta-seat-impl.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/native/meta-seat-impl.c#L2425)).
  One `wl_keyboard` stands for all the keyboards of the seat
  ([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2578-L2592)).
- **It keeps the state of the keyboard**: which keys are down, which
  modifiers are on, and which layout is in use (part 3).
- **It sends the keymap** when rappel creates its `wl_keyboard`, and again
  when the keymap changes
  ([meta-wayland-keyboard.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-keyboard.c#L786),
  [L147-L156](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-keyboard.c#L147-L156)).
- **It gives the keys to one window**, the one with the focus, at its
  toplevel surface
  ([meta-wayland.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland.c#L485-L495)).
  It sends `enter` when the focus comes, `leave` when it goes, and keys
  only in between
  ([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2674-L2704)).
- **It sends each press and release** with the key code of the kernel,
  and after a key that changes the modifiers, the new modifiers (part 3).
- **It repeats a held key.** On GNOME 50 and 51 it sends the repeats
  itself (part 6).
- **It passes each key through the input method**, IBus, while rappel
  has text input enabled, and sends what IBus composes as a preedit and
  text (part 8).
- **It sends the hotkey**, through the GlobalShortcuts portal rather than
  `wl_keyboard`, also while rappel is hidden
  ([The hotkey](#the-hotkey)).

What rappel does:

- **It keeps a copy of the state.** It compiles the keymap with xkbcommon,
  and sets its state from the modifiers that GNOME Shell sends (parts 2
  and 3).
- **It works out what each key means**: which key it is, the text it
  types and the modifiers held (part 4).
- **It composes dead keys** (part 5).
- **It repeats keys** on a compositor that leaves the repeats to it
  (part 6).
- **It encodes each key** for the program in the terminal, in the form
  that the program asked for (part 7).

All of it runs on the main thread of rappel, in its calloop event loop
(vision 7). The hotkey alone comes on a thread of its own.

## 1. The key code

Each key has a number, its key code, which names its place on the
keyboard, not what is printed on it. The Linux kernel lists the codes in
`input-event-codes.h`: `KEY_A`, 30, is the key that shows A on a US
keyboard, whatever layout is in use
([input-event-codes.h](https://github.com/torvalds/linux/blob/v6.17/include/uapi/linux/input-event-codes.h#L105)).
The Y key, `KEY_Y`, 21, types y with a US layout and z with a German one:
the code stays the same, and only the layout changes what the key gives.

GNOME Shell passes the code as it is in each `wl_keyboard.key` event. XKB
keymaps, which come from X11, number the keys of Linux 8 higher than the
kernel does, so rappel adds 8 before it asks xkbcommon about a key
(`keycode` in `crates/rappel-linux/src/keyboard.rs`;
[wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2594-L2603),
[xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L99-L109)).

## 2. The keymap

The keymap is a text in the format of XKB. It describes every key: the
keysyms it gives at each level of each layout, and which modifiers it
sets. The US layout of xkeyboard-config holds, among others, these two
lines
([us](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/us#L10),
[L35](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/us#L35)):

```text
key <AE02> {[ 2, at ]};
key <AC01> {[ a, A ]};
```

`<AC01>` is the name of the key with the code `KEY_A`, 38 in XKB
([evdev](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/keycodes/evdev#L39)),
and the keysyms between the brackets are its levels: `a` at the first,
`A` at the second. The German layout gives `<AD06>`, the key of `KEY_Y`,
the keysyms `z` and `Z`, and two more at the levels that AltGr picks
([de](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/de#L18)).

GNOME Shell sends the keymap as a `wl_keyboard.keymap` event: a file
descriptor and a size
([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2605-L2617)).
The file is a sealed memory file that Mutter hands to every client of
`wl_keyboard` version 7 or later, so a client that moves its read offset
moves it for the others
([meta-wayland-keyboard.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-keyboard.c#L126-L129),
[mtk-anonymous-file.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/mtk/mtk/mtk-anonymous-file.c#L295-302)).
`Keys::read_keymap` in `crates/rappel-linux/src/keyboard.rs` therefore:

1. reads the file from offset 0 with `read_exact_at`, which leaves the
   offset alone;
2. cuts the text at its first NUL byte, which ends the keymap;
3. compiles it with `Keymap::new_from_string`. The crate's
   `Keymap::new_from_fd`, which maps the file, is unsafe, and rappel keeps
   unsafe code in `rappel-unsafe` only (vision 6.3).

A keymap that cannot be read or compiled leaves rappel without keys until
the next one, with a warning in the log. Keys that come before the first
keymap are dropped.

## 3. The state: modifiers and layouts

GNOME Shell holds the state of the keyboard: which keys are down, which
modifiers are on, and which layout is in use. xkbcommon calls the
compositor the server and the program a client: the server feeds the keys
into its state and sends the result, and the client copies it
([xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L1843-L1866)).

So rappel never feeds its keys into its own state. After each key that
changes the modifiers, GNOME Shell sends a `wl_keyboard.modifiers` event
with four numbers, and rappel puts them into its `xkb::State`
(`Keys::set_modifiers`;
[wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2706-L2727)):

| Number    | What it holds                                               | Example                                      |
| --------- | ----------------------------------------------------------- | -------------------------------------------- |
| depressed | the modifiers whose keys are held down                      | Shift, while it is held                      |
| latched   | the modifiers that apply to the next key only               | Shift, after a key that latches it           |
| locked    | the modifiers that stay on until their key is pressed again | Caps Lock, Num Lock                          |
| group     | the layout in use, counted from 0                           | 1, after a switch from US to a second layout |

Sources for the meanings:
[xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L1882-L1895).

### Levels

The state picks the level of each key, and so its keysym
([xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L188-L199)).
These come from the tests in `keyboard.rs`:

| Key code  | Layout  | Held        | Keysym        | Text   |
| --------- | ------- | ----------- | ------------- | ------ |
| `KEY_A`   | US      | nothing     | `a`           | a      |
| `KEY_A`   | US      | Shift       | `A`           | A      |
| `KEY_Y`   | German  | nothing     | `z`           | z      |
| `KEY_Q`   | German  | AltGr       | `at`          | @      |
| `KEY_C`   | Russian | nothing     | `Cyrillic_es` | U+0441 |
| `KEY_KP1` | US      | nothing     | `KP_End`      | none   |
| `KEY_KP1` | US      | Num Lock on | `KP_1`        | 1      |

The German layout puts @ at the third level of the Q key, and AltGr picks
that level
([latin](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/latin#L19),
[de](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/de#L4-L37)).

### Modifiers

XKB has eight real modifiers: Shift, Lock, Control and Mod1 to Mod5. The
names that programs know, such as Alt and Super, are virtual modifiers,
which the keymap puts on real ones. In the pc symbols of
xkeyboard-config, Alt and Meta are on Mod1, Num Lock on Mod2, Super on
Mod4, and AltGr on Mod5
([pc](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/pc#L29-L56)).

A `KeyEvent` carries the eight modifiers of the kitty keyboard protocol
(`Mods` in `crates/rappel-vt/src/mods.rs`). When the keymap comes,
rappel finds the real modifiers under each of them, by switching real
modifiers on and off in a state of its own and asking xkbcommon which
names it reports (`modifiers` in `keyboard.rs`):

| Modifier of the protocol | Its name in the keymap | Real modifier in the pc symbols                             |
| ------------------------ | ---------------------- | ----------------------------------------------------------- |
| Shift                    | `Shift`                | Shift                                                       |
| Alt                      | `Alt`, else `Mod1`     | Mod1                                                        |
| Ctrl                     | `Control`              | Control                                                     |
| Super                    | `Super`, else `Mod4`   | Mod4                                                        |
| Hyper                    | `Hyper`                | none, unless an option of xkeyboard-config adds it          |
| Meta                     | `Meta`                 | Mod1, which Alt has already, so rappel does not report Meta |
| Caps Lock                | `Lock`                 | Lock                                                        |
| Num Lock                 | `NumLock`, else `Mod2` | Mod2                                                        |

A modifier counts only on the real modifiers that no modifier above it in
the table uses. Otherwise every Alt would come with Meta, since xkbcommon
may report a virtual modifier as on when another one on the same real
modifier is
([xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L2232-L2235);
plan decision "Hyper and Meta count only on a real modifier"). AltGr has
no bit in the protocol: it only picks levels.

## 4. What a key means: the KeyEvent

For each key event, rappel builds a `KeyEvent` of `rappel-vt`
(`Keys::press` and `Keys::event` in `keyboard.rs`, `KeyEvent` in
`crates/rappel-vt/src/keys.rs`). It carries what the kitty keyboard
protocol needs (plan step 12):

```mermaid
classDiagram
    class KeyEvent {
        +Key key
        +KeyAction action
        +Mods mods
        +Mods consumed
        +String text
        +Option~char~ base
    }
    class Key {
        <<enumeration>>
        Char(char)
        Escape, Enter, Tab, Backspace
        Left, Right, Up, Down, Home, End
        Insert, Delete, PageUp, PageDown
        F(u8)
        Keypad(KeypadKey)
        Media(MediaKey)
        Modifier(ModifierKey)
        CapsLock, NumLock, ScrollLock
        Menu, PrintScreen, Pause
    }
    class KeyAction {
        <<enumeration>>
        Press
        Repeat
        Release
    }
    KeyEvent *-- Key
    KeyEvent *-- KeyAction
```

- **`key`** says which key it is, whatever the modifiers held: Ctrl+a and
  Ctrl+Shift+a are both the key a, with other modifiers. rappel looks in
  this order (`key` in `keyboard.rs`):
  1. a key of the keypad, by the keysym of the level held, since Num Lock
     picks between the digits and the moves;
  2. a function key, such as Escape, Enter, the arrows, F1 to F35, the
     media keys and the modifier keys, by the keysym of the first level,
     then of the level held;
  3. the character of the first level, then of the level held.

  So Shift+a is the key a, Shift+Tab, whose keysym is `ISO_Left_Tab`, is
  still Tab, and AltGr+q on a German layout is the key q, as in Ghostty
  (plan decision "The key of a `KeyEvent` is the keysym at the first
  level").
- **`text`** is what the key types: the characters of the keysyms at the
  level held, or nothing when one of them is a control character. Enter,
  Tab, Escape and Backspace type nothing here. Ctrl+c has the text c:
  xkbcommon would give the control character 0x03 that Ctrl makes
  ([xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L586-L595)),
  which the encoding of part 7 makes itself where it needs it.
- **`mods`** are the modifiers of the protocol that are on. A modifier key
  carries its own modifier on its press, though GNOME Shell sets it only
  after the key, and its release keeps it while another key of the same
  modifier is held, as the protocol asks (plan decision "A modifier key
  sets its own modifier").
- **`consumed`** are the modifiers that may change the keysym of this key,
  as xkbcommon reports them
  ([xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L2338-L2396)).
  For a letter of the US layout they are Shift and Caps Lock. They tell
  the encoding of part 7 that Shift made the A of Shift+a, rather than
  asking for a shortcut.
- **`base`** is the key at the same place on the US PC-101 layout, which
  the kitty protocol can report, so that shortcuts work on any layout
  ([keyboard-protocol.rst](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L170-L174)).
  rappel takes it from a table by key code (`base` in `keyboard.rs`).
- **`action`** is a press, a repeat (part 6) or a release.

Examples, from the tests in `keyboard.rs`:

| Keys typed            | Layout  | `key`                 | `text` | `mods`      | `base` |
| --------------------- | ------- | --------------------- | ------ | ----------- | ------ |
| a                     | US      | `Char('a')`           | a      | none        | a      |
| Shift+a               | US      | `Char('a')`           | A      | Shift       | a      |
| a, Caps Lock on       | US      | `Char('a')`           | A      | Caps Lock   | a      |
| Ctrl+c                | US      | `Char('c')`           | c      | Ctrl        | c      |
| Ctrl+Shift+1          | US      | `Char('1')`           | !      | Ctrl, Shift | 1      |
| Shift+Tab             | US      | `Tab`                 | none   | Shift       | none   |
| 1 of the keypad       | US      | `Keypad(End)`         | none   | none        | none   |
| the same, Num Lock on | US      | `Keypad(One)`         | 1      | Num Lock    | none   |
| Left Shift            | US      | `Modifier(LeftShift)` | none   | Shift       | none   |
| Y                     | German  | `Char('z')`           | z      | none        | y      |
| AltGr+q               | German  | `Char('q')`           | @      | none        | q      |
| C                     | Russian | `Char('\u{441}')`     | U+0441 | none        | c      |

## 5. Dead keys and compose

On a German layout, the key left of Backspace, `KEY_EQUAL`, gives the
keysym `dead_acute` at its first level
([de](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.46/symbols/de#L15)).
It types nothing. The next key decides: e makes e with an acute, U+00E9,
and a key that no sequence continues with cancels it. A compose table lists
such sequences; libxkbcommon reads it, and a compose state follows the keys
through it
([xkbcommon-compose.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon-compose.h#L29-L61)).

`Keys::press` feeds the keysym of each press to the compose state, and
acts on what it answers:

| Answer    | What rappel does                                                                   |
| --------- | ---------------------------------------------------------------------------------- |
| composing | the key starts or continues a sequence: no event                                   |
| composed  | the press of the last key carries the composed text, with its own key: `e`, U+00E9 |
| cancelled | the key ends the sequence without a match: no event, and none for its release      |
| nothing   | the key is not part of a sequence: its event as usual                              |

Only presses go through compose. The release of e, and its repeats, carry
its own text e. A sequence also ends when the focus leaves, so that a dead
key typed before does not join the first key after the focus comes back
(plan decision "A key that ends a compose sequence without a match is
dropped").

The table depends on the locale. rappel takes it from `LC_ALL`, else
`LC_CTYPE`, else `LANG`, else `C`, as libxkbcommon suggests (`locale` in
`keyboard.rs`;
[xkbcommon-compose.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon-compose.h#L132-L176)).
libxkbcommon then looks for the user's own Compose file, named by
`XCOMPOSEFILE`, or at `$XDG_CONFIG_HOME/XCompose` or `~/.XCompose`,
before the file of the system for that locale
([xkbcommon-compose.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon-compose.h#L180-L218)).
Without a table, rappel says so in the log, and dead keys do not compose.

While rappel has text input enabled, GNOME Shell passes every key
through IBus first, and IBus composes dead keys itself (part 8): rappel
then sees none of the keys of a sequence. rappel composes on a compositor
without text-input-v3, with no input method running, and while text input
is off, such as while the question before closing busy tabs shows.

## 6. Repeats

A held key types again and again, after a delay. Wayland lets either side
do it:

- **The program repeats.** The compositor sends `repeat_info` with a rate,
  in keys per second, and a delay, in milliseconds, and the program
  repeats the key with a timer of its own
  ([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2737-L2756)).
- **The compositor repeats.** Since version 10 of `wl_keyboard`, it can
  send a rate of 0, then a `key` event in the state `repeated` for each
  repeat
  ([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2657-L2704)).

GNOME 50 and 51 do the second. The links below point to Mutter 51, and
Mutter 50 has the same code
([meta-wayland-versions.h](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/wayland/meta-wayland-versions.h#L38),
[meta-wayland-keyboard.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/wayland/meta-wayland-keyboard.c#L805-L806)).
Mutter offers `wl_seat` in version 10
([meta-wayland-versions.h](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-versions.h#L38)),
smithay-client-toolkit binds it in any version up to 10
([mod.rs](https://github.com/Smithay/client-toolkit/blob/v0.21.1/src/seat/mod.rs#L99)),
and Mutter gives the `wl_keyboard` the version of the seat
([meta-wayland-keyboard.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-keyboard.c#L781-L782)).
To a `wl_keyboard` of version 10, Mutter sends a rate of 0, and the
repeats as `repeated` key events
([L375-L409](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-keyboard.c#L375-L409),
[L276-L294](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-keyboard.c#L276-L294)).
A harness test checks that a held key reaches rappel as repeats
(`crates/rappel-linux/tests/band.rs`).

```mermaid
sequenceDiagram
    participant Shell as GNOME Shell
    participant Linux as rappel-linux
    participant Main as rappel main loop
    Shell->>Linux: repeat_info: rate 0
    Shell->>Linux: key 30 pressed
    Linux->>Main: KeyEvent a, Press, text a
    Note over Shell: after the delay
    loop while the key is held
        Shell->>Linux: key 30 repeated
        Linux->>Main: KeyEvent a, Repeat, text a
    end
    Shell->>Linux: key 30 released
    Linux->>Main: KeyEvent a, Release
```

A repeat keeps the key of its press, and takes the modifiers and the text
of its own time: Shift pressed while a repeats makes the next repeats A
(`Keys::repeat`). A release keeps the key of its press too, so a key of
the keypad pressed as End is released as End, even when Num Lock changed
meanwhile.

On a compositor that gives a rate, `Repeat` in `keyboard.rs` repeats the
key itself, with a timer in the main loop. The first repeat comes after
the delay, the next ones every 1 / rate seconds. It repeats the last key
pressed that the keymap repeats, as Mutter's own repeat does
([meta-seat-impl.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/native/meta-seat-impl.c#L694-718)):

- the keymap says which keys repeat; Shift, for one, does not
  ([xkbcommon.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon.h#L1770-L1785));
- a key that does not repeat, such as Shift pressed meanwhile, leaves the
  repeat running;
- a second key that repeats takes the repeat over;
- the release of the key that repeats stops it, and so do the focus
  leaving, a new keymap and a new `repeat_info`.

rappel reports a repeat or a release only for a key whose press it
reported. A key held when the focus came is in the list of the `enter`
event, but the protocol tells programs not to make presses of that list
([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2619-L2638)),
and a key that compose took has no event either. Their releases would
reach a program as the end of a press it never saw.

## 7. From a KeyEvent to bytes

A program in a terminal reads keys as bytes. `Terminal::encode_key` in
`crates/rappel-vt/src/terminal.rs` turns a `KeyEvent` into them
(`encode` in `crates/rappel-vt/src/keys.rs`). It picks the form that the
program asked for, with escape sequences that the program printed earlier:

- **The kitty keyboard protocol**, while the program has set any of its
  flags, such as with `CSI > 1 u`. The primary and the alternate screen
  each keep a stack of flags of their own, as the protocol asks
  ([keyboard-protocol.rst](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L281-L339)).
- **The legacy forms** otherwise: those of xterm, changed by the modes of
  the cursor keys (DECCKM) and the keypad and by modifyOtherKeys, and the
  CSI u form of fixterms for the Ctrl combinations that have no other. A
  release sends nothing.

The kitty protocol was made because the legacy forms are ambiguous and
incomplete: they carry no repeats or releases, few modifiers, and an `ESC`
alone looks like the start of a sequence
([keyboard-protocol.rst](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L4-L26)).

| Keys typed | Legacy                          | Kitty, flag 1  |
| ---------- | ------------------------------- | -------------- |
| a          | `a`                             | `a`            |
| Shift+a    | `A`                             | `A`            |
| Ctrl+c     | 0x03                            | `CSI 99 ; 5 u` |
| Alt+a      | `ESC a`                         | `CSI 97 ; 3 u` |
| Escape     | `ESC`                           | `CSI 27 u`     |
| Enter      | `CR`                            | `CR`           |
| Up         | `CSI A`, or `SS3 A` with DECCKM | `CSI A`        |
| Ctrl+Up    | `CSI 1 ; 5 A`                   | `CSI 1 ; 5 A`  |
| F5         | `CSI 15 ~`                      | `CSI 15 ~`     |

The number after the `;` is 1 plus the sum of the modifiers: Shift 1,
Alt 2, Ctrl 4, and so on. `docs/sequences.md` lists every form, under
"Keys" and "The kitty keyboard protocol", with the reason for each.

While a program sets new line mode (LNM), a key that sends `CR` sends
`LF` after it, as a VT510 does for its Return key.

In a paragraph whose direction is right to left, which a program sets
with SCP (`docs/sequences.md`), Left sends what Right would send, and the
other way round, those of the keypad too, so that Left moves the cursor of
readline to the left over right-to-left text. Home and End do not swap, as
the proposal for right-to-left text in terminals asks
([arrow keys](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/arrow-key-swapping.html)).
`encode_key` swaps them while mode 1243 is set, as it is by default, and
also with BDSM reset, as VTE does
([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5443-L5486)).
The first row of the paragraph that the cursor is in gives the direction.

`encode_key` takes from the `KeyEvent` what each form needs:

- the **text** for the keys that type, and with Alt the text after `ESC`;
- the **key**, for the code of a CSI form: 99 is the code point of c, so
  Ctrl+c and Ctrl+Shift+c have the same code;
- the **consumed** modifiers, so that under the kitty protocol Shift+a
  sends A rather than a CSI form, and an Alt that the layout used to make
  a character adds no `ESC`;
- the **base** key, for Ctrl on a layout whose letters are not ASCII: Ctrl
  with the C key of a Russian layout sends 0x03, as on a US one. Flag 4 of
  the kitty protocol also reports it, after the code of the key, as in
  `CSI code : shifted : base u`;
- the **action**, for the repeats and releases that flag 2 of the kitty
  protocol reports.

The main loop encodes each key at once and queues the bytes for the IO
thread, which writes them to the PTY, without waiting for a frame
(`Io::send_key` in `crates/rappel/src/io.rs`, `docs/rendering.md`,
threads). The line discipline of the PTY may echo them, and the shell
reads them. A key that sends bytes also brings a view scrolled back into
the scrollback to the bottom.

rappel keeps the keys of its bindings for itself (`KeyMap` in
`crates/rappel/src/bindings.rs`). By default these are:

| Keys                 | Action                           | What they do                                                                |
| -------------------- | -------------------------------- | --------------------------------------------------------------------------- |
| Ctrl+Shift+C         | `copy`                           | copy the selection to the clipboard                                         |
| Ctrl+Shift+L         | `copy-last-output`               | copy the output of the last command that printed text                       |
| Ctrl+Shift+V         | `paste`                          | paste the clipboard                                                         |
| Shift+Insert         | `paste-selection`                | paste the primary selection, the text selected last with the mouse          |
| Ctrl+Shift+T         | `new-tab`                        | open a tab                                                                  |
| Ctrl+Shift+W         | `close-tab`                      | close the tab                                                               |
| Ctrl+Page Up         | `previous-tab`                   | switch to the previous tab                                                  |
| Ctrl+Page Down       | `next-tab`                       | switch to the next tab                                                      |
| Ctrl+Shift+Page Up   | `move-tab-left`                  | move the tab left                                                           |
| Ctrl+Shift+Page Down | `move-tab-right`                 | move the tab right                                                          |
| Alt+1 to Alt+9       | `switch-tab 1` to `switch-tab 9` | switch to the tab at that place                                             |
| Ctrl+Shift+O         | `tab-list`                       | open or close the tab list                                                  |
| Ctrl+Shift+R         | `rename-tab`                     | rename the tab                                                              |
| Ctrl+Shift+E         | `split-right`                    | split the focused pane, with the new pane to the right                      |
| Ctrl+Shift+D         | `split-down`                     | split the focused pane, with the new pane below                             |
| Ctrl+Shift+X         | `close-pane`                     | close the focused pane, and the tab with its last pane                      |
| Ctrl+Super+Left      | `focus-pane-left`                | move the focus to the pane on the left                                      |
| Ctrl+Super+Right     | `focus-pane-right`               | move the focus to the pane on the right                                     |
| Ctrl+Super+Up        | `focus-pane-up`                  | move the focus to the pane above                                            |
| Ctrl+Super+Down      | `focus-pane-down`                | move the focus to the pane below                                            |
| Shift+Page Up        | `scroll-page-up`                 | scroll the view a page back                                                 |
| Shift+Page Down      | `scroll-page-down`               | scroll the view a page forward                                              |
| Ctrl+Shift+Up        | `scroll-line-up`                 | scroll the view a row back                                                  |
| Ctrl+Shift+Down      | `scroll-line-down`               | scroll the view a row forward                                               |
| Shift+Home           | `scroll-to-top`                  | scroll the view to the oldest row                                           |
| Shift+End            | `scroll-to-bottom`               | scroll the view to the bottom                                               |
| Ctrl+Shift+Left      | `scroll-to-previous-prompt`      | scroll the view to the prompt above its top row                             |
| Ctrl+Shift+Right     | `scroll-to-next-prompt`          | scroll the view to the prompt below its top row                             |
| Ctrl+Shift+F         | `search`                         | open the search field                                                       |
| Ctrl+Shift+P         | `pick`                           | label the texts on the screen to take one with its label                    |
| Ctrl+Shift+S         | `copy-mode`                      | start or leave copy mode, which selects text with the keys                  |
| Ctrl+Shift+A         | `next-tab-that-needs-you`        | switch to the next tab that needs the user, the most urgent first           |
| Ctrl+Shift+M         | `toggle-system-monitor`          | show or hide the system monitor panel, once `enabled #true` turns it on     |

None of them, nor their repeats and their release, reaches the shell. The
repeats of the keys that switch or move tabs or scroll the view act
again; the others act once.

The keys that scroll the view are VTE's
([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5164-L5253)).
As in VTE, they scroll only on the normal screen: on the alternate screen
of a full-screen program, such as less or vim, they reach the program,
with their repeats and their release. A prompt is a row that the shell
marks with OSC 133 A, and the output of a command runs from where the
shell sends OSC 133 C to where the next prompt starts, or to the cursor
while the command runs (`docs/sequences.md`). `copy-last-output` copies
it to the clipboard without the blank rows at its end, and does nothing
when no command printed text. `paste-selection` pastes what a middle click
pastes, also while the desktop turns the middle click off
(`gtk-enable-primary-paste`), and never the clipboard.

The `keys` group of `config.kdl` changes the bindings:

```kdl
keys {
    bind "Ctrl+Shift+N" { new-tab }
    bind "Alt+0" { switch-tab 10 }
    unbind "Ctrl+Shift+C"
}
```

- A key is a list of modifiers, `Ctrl`, `Shift`, `Alt` and `Super`, joined
  by `+` to the name of a key as xkbcommon names keysyms, such as `T`,
  `Page_Up`, `F5` or `minus`
  ([xkbcommon-keysyms.h](https://github.com/xkbcommon/libxkbcommon/blob/xkbcommon-1.13.2/include/xkbcommon/xkbcommon-keysyms.h)),
  without the `XKB_KEY_` in front. A letter names its key in either case,
  and Shift is a modifier of its own. A sign names what its key types
  without Shift, as rappel reads the key, so on a US layout the key of `=`
  and `+` is `equal`, not `plus`. A key of the keypad has a name of its
  own, such as `KP_Page_Up`, which `Page_Up` does not match.
- A key matches only while exactly its modifiers are held. Caps Lock and
  Num Lock do not count.
- A digit always matches the base key, so that Alt with a digit works
  where the digits need Shift, as on a French layout. Another letter or
  sign matches the key that types it, and on a layout whose letters are
  not ASCII, the base key, as for Ctrl.
- `bind` gives a key an action, which keeps its other keys. `switch-tab`
  takes the place of the tab, from 1. A key bound twice keeps the later
  binding, and the earlier one is a problem.
- `unbind` removes the default binding of a key, so that the key reaches
  the program, and `unbind "all"` removes every default. It touches only
  the defaults, so its place among the binds does not matter.
- A key that does not parse, an action that rappel lacks, and an `unbind`
  of a key without a default binding are problems, logged with their
  place, as for every setting (`docs/vision.md`, section 15). The key
  then keeps its default.
- The bindings follow a change of the file from the next key press, and
  `rappel config defaults` prints the defaults.

While the tab list shows, every key goes to it and none to the shell:
typing filters the list, Backspace removes the last character, Up and
Down move the selection, Enter switches to the selected tab, and Escape
or a key bound to `tab-list` closes the list (`list_key` in the same
file). The key that closes it keeps its repeats and its release from the
shell.

While the menu of a tab shows, every key goes to it too: Up and Down move
the selection, Enter chooses the selected item, if there is one, and
Escape closes the menu. The keys that rappel keeps do nothing then, and
the key that closes the menu keeps its repeats and its release from the
shell too.

While the list of a card of the system monitor shows, every key goes to
it as well, and only Escape does something: it closes the list. The key
bound to `toggle-system-monitor` still hides the panel, and the list with
it. The key that closes the list keeps its repeats and its release from
the shell.

While the field of a tab's name shows, every key goes to it as well. It
opens with the name selected, so typing replaces the name and Backspace
erases it all; after that, typing adds at the end and Backspace removes
the last character. Enter keeps the name if it was edited, Escape leaves
it as it was, and the key that closes the field keeps its repeats and its
release from the shell.

While the search field shows, every key goes to it as well
(`search_key` in the same file). It opens with the text of the last
search selected, so typing replaces it, and searches as the text
changes; the text of the last search is searched again only once Enter
or Shift+Enter is pressed. Backspace removes the last character, or the
whole selected text. Enter and Ctrl+G go to the older match, Shift+Enter and
Ctrl+Shift+G to the newer one, as in Ptyxis
([ptyxis-find-bar.ui](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.ui#L46-L53),
[ptyxis-find-bar.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.c#L240-L241)),
Alt+C, Alt+W and Alt+R switch matching case, whole words and regular
expressions, the letters that Ptyxis underlines in the names of these
options
([ptyxis-find-bar.ui](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.ui#L95-L111)),
and Escape closes the field. A key bound to `paste` pastes the first line
of the clipboard into the field, and one bound to `paste-selection` the
first line of the primary selection. The key that closes the field keeps
its repeats and its release from the shell.

While quick pick shows its labels, every key goes to it as well
(`Picker::key` in `crates/rappel/src/pick.rs`). A letter matches a label
by the key that types it, or by its base key on a layout whose letters
are not ASCII, as the bindings match. The letters of a label pick its
text: alone they copy it to the clipboard, with Shift they type it into
the pane as a paste, and with Ctrl they open it, a URL through the
portal and a path as a file. With Ctrl, a link of OSC 8 shows its target
first and opens on Enter. After the first letter of a two-letter label
only the labels that start with it show, with their second letter, and
Backspace takes the letter back. A letter that starts no label does
nothing, Escape closes the pick, and so does the key bound to `pick`.
Ctrl and Shift that are still held from the key that opened the pick
count for a label only once they are released and pressed again, so
that a label typed before they are released copies its text. The key
that closes the pick keeps its repeats and its release from the shell.

While copy mode lasts, every key goes to it as well
(`crates/rappel/src/copying.rs`), and a letter or a sign matches by the
character it types, or by its base key on a layout whose letters are
not ASCII, with Shift making a letter a capital. The keys move the
cursor of copy mode:

| Keys                              | Move                                     |
| --------------------------------- | ---------------------------------------- |
| the arrows, `h` `j` `k` `l`       | by a cell or a row                       |
| Ctrl with Left and Right, `b` `w` | by a word, as a double click selects one |
| Home and End, `0` `$`             | to the start or the end of the line      |
| Page Up and Page Down             | by a page                                |
| `g` and `G`                       | to the top or the bottom                 |
| `[` and `]`                       | to the previous or next prompt           |

`v` starts or ends a selection of cells and `V` one of lines, which
follows the cursor; `o` selects the output of the command under the
cursor, where the shell sends the marks of OSC 133. `y` or Enter copies
the selection to the clipboard and leaves copy mode. Escape clears the
selection, or leaves when there is none, and so does the key bound to
`copy-mode`. `/` opens the search field, whose keys come first while it
shows, and when it closes the cursor goes to the start of the match that
showed. The key that leaves copy mode keeps its repeats and its release
from the shell. A label in the tab bar says that copy mode lasts and that
Escape leaves it, and a click on the label, as any click, leaves it too.

While the question asked before busy tabs close shows, every key goes to
it too: Tab, Left and Right move the focus between Cancel and Close,
Enter or Space presses the button with the focus, which starts on Cancel,
and Escape cancels (`question_key` in the same file). The ring of the
focus shows once a key was pressed, as GTK shows it. The key that closes
the question keeps its repeats and its release from the shell.

The keys of the tab list, the menu, the list of a card, the fields,
quick pick, copy mode and the question come before the bindings, so that a
binding never takes them, but for `toggle-system-monitor` over the list of a
card. The repeats and the release of a bound key, such as the one that
opened them, stay with its binding, so that holding Ctrl+Shift+R types
nothing into the field.

## 8. Input methods

An input method turns keys into text that a keyboard cannot type key by
key, such as Chinese, Japanese or Korean, or a letter with an accent from
a dead key. On GNOME it is IBus, and even a plain layout is an engine of
IBus
([keyboard.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/status/keyboard.js#L510-L524)).
A program reaches it through the compositor, with text-input-v3
([text-input-v3](https://wayland.app/protocols/text-input-unstable-v3)),
which Mutter 50 serves in version 1 and Mutter 51 in version 2
([meta-wayland-versions.h](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-versions.h#L51)).

1. **rappel enables text input.** When the keyboard focus comes to its
   toplevel, GNOME Shell sends the `enter` of text input too. rappel then
   enables it for what has the keys: the terminal, with the purpose
   `terminal`, or the search field, the field of a name or the filter of
   the tab list, with the purpose `normal`. While the question before
   closing busy tabs, the menu of a tab or the list of a card of the
   system monitor shows, nothing takes text, and
   rappel disables it (`Platform::set_text_input`,
   `crates/rappel-linux/src/text_input.rs`). By default, with
   `input-method "auto"`, rappel enables it only while GNOME's input
   sources hold an input method, which the desktop portal serves
   ([settings.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/settings.c#L444-L455)).
   For a keyboard layout IBus runs its simple engine, which adds nothing
   to the dead keys and compose that rappel does itself (part 5)
   ([ibusenginesimple.c](https://github.com/ibus/ibus/blob/1.5.34/src/ibusenginesimple.c#L208-L210)).
   On KDE Plasma `"auto"` follows KWin instead, which starts the input
   method that System Settings names on its Virtual Keyboard page. The
   portal says whether it names one
   ([settings.cpp](https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.7/src/settings.cpp#L49-L125)).
   `input-method #true` and `#false` decide whatever the desktop says.
2. **GNOME Shell asks IBus about each key.** From then on it gives every
   key to IBus first, and waits for the answer
   ([inputMethod.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/misc/inputMethod.js#L404-L433)).
   A key that IBus takes never reaches rappel as a key. A key that it
   does not take, such as Enter or Ctrl+C, comes back after that round
   trip as a key event
   ([clutter-input-method.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/clutter/clutter/clutter-input-method.c#L384-L408)),
   and takes parts 1 to 7. A click, or a key after rappel disables text
   input, skips IBus
   ([meta-wayland-text-input.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-text-input.c#L1165-L1190)),
   so it can reach rappel before a key that IBus still holds. Only input
   faster than the round trip sees that, such as that of the harness
   tests, which wait for rappel to take a key first.
3. **IBus answers with a preedit and text.** The preedit is the text
   being composed; the text is what IBus has composed. The segment that
   the input method converts comes as a hint on the preedit, of the kind
   `selection`
   ([meta-wayland-text-input.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-text-input.c#L195-L221)).
   All of it applies at a `done` event, the text first (`Ime` in
   `text_input.rs`).
4. **rappel types the text and shows the preedit.** The text goes to the
   shell as it is, also under the kitty keyboard protocol, as foot and
   Ghostty send it, or to the field that has the keys. The preedit shows
   over the row of the cursor, underlined, with the cursor as a bar at
   its caret, and a part that the input method selects shows reversed
   (`Snapshot::show_preedit` in `crates/rappel-vt/src/snapshot.rs`). The
   fields show no preedit.
5. **rappel tells where the caret is.** It sends the cell where the cursor
   shows, which on a row with right-to-left text need not be its column
   in the text, or the field, as the cursor rectangle, so that the window
   of candidates opens next to it: when it enables text input, as a
   preedit starts, and before each frame while the preedit shows. GNOME
   Shell passes each rectangle through IBus to that window, so a rectangle
   for every key typed would slow every key.

A dead key on a German layout, then e, while the shell waits for a
command, as the harness test `types_text_from_the_input_method` in
`crates/rappel/tests/input_method.rs` types them:

```mermaid
sequenceDiagram
    participant Shell as GNOME Shell
    participant IBus
    participant Linux as rappel-linux
    participant Main as rappel main loop
    Shell->>IBus: dead_acute pressed
    IBus-->>Shell: taken, preedit: the accent
    Shell->>Linux: preedit_string, done
    Linux->>Main: Preedit: the accent
    Shell->>IBus: e pressed
    IBus-->>Shell: taken, text: e with an acute
    Shell->>Linux: preedit_string empty, commit_string, done
    Linux->>Main: Committed: e with an acute
    Linux->>Main: Preedit: none
    Main->>Main: queue the text for the IO thread and the PTY
    Shell->>IBus: Enter pressed
    IBus-->>Shell: not taken
    Shell->>Linux: key 28 pressed
    Linux->>Main: KeyEvent Enter, Press
```

The round trip through IBus adds to the latency of every key, also of
those that IBus does not take; the plan of M6, `docs/plans/daily.md`,
step 10, records what it costs. A desktop with keyboard layouts alone
spares it by default.

## The focus

GNOME Shell sends keys only to the window with the keyboard focus. rappel
holds it on its toplevel surface, not on the band (`docs/rendering.md`,
part 6).

- **When the focus leaves**, the protocol forgets which keys are down
  ([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L2640-L2655)).
  rappel stops its repeat (`KeyboardEvents` in
  `crates/rappel-linux/src/wayland.rs`), then ends a compose sequence,
  forgets the keys it saw pressed and drops the modifiers held, keeping
  the locks (`Keys::leave`). A key held while the focus leaves gets no
  release. The pointer takes its modifiers from the keyboard, so a click
  on the band after Alt+Tab carries no Alt. Text input leaves with the
  focus, and a preedit that shows ends (part 8).
- **On GNOME the binary learns about the focus from the window**, not from
  `wl_keyboard`: GNOME Shell marks the window activated in its configure
  events, and `rappel-linux` passes the change on as `Event::Focus`
  (`configure` in `crates/rappel-linux/src/wayland.rs`). The binary uses
  it to decide whether the hotkey hides the window or gives it the focus
  (`Toggle::request` in `crates/rappel/src/toggle.rs`), and to hide the
  band when the focus leaves, if `hide-on-focus-loss` is on (`run` in
  `crates/rappel/src/main.rs`).
- **On KDE Plasma it learns about the focus from `wl_keyboard`**, whose
  `enter` and `leave` name the surface that gets and loses the keys. The
  band is in a layer surface there, which no compositor marks as activated
  (`focus_layer` in `crates/rappel-linux/src/wayland.rs`).
- **The binary tells `rappel-vt` about the focus** (`Io::set_focus`),
  which reports it to a program that set mode 1004
  (`docs/sequences.md`, modes), and draws the cursor as a hollow box while
  the focus is away. While the focus is in, the cursor blinks as the
  desktop and the program's DECSCUSR say, and a key press starts its cycle
  again with the cursor shown, as in VTE (`Blink::key` in
  `crates/rappel/src/blink.rs`).

## The hotkey

The hotkey that shows and hides rappel does not come through `wl_keyboard`,
which sends keys only to the window with the focus. On GNOME and on KDE
Plasma it comes from the GlobalShortcuts portal, over D-Bus, also while
rappel is hidden (vision 8.5):

1. At start, the binary binds a shortcut with the ID `toggle` and the
   preferred trigger F12 (`HOTKEY` and `HOTKEY_TRIGGER` in
   `crates/rappel/src/main.rs`). GNOME asks the user to confirm a
   shortcut whose ID it has not stored yet, and answers with the key the
   user picked, as a text such as `Press F12`
   ([globalshortcuts.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/globalshortcuts.c#L325-L382)),
   which rappel logs.
   `rappel run --window` binds none, since GNOME shows and hides its window
   as any other.
2. The D-Bus thread of `rappel-linux` waits for the portal's `Activated`
   signal, sent when the key goes down, and `Deactivated`, sent when it
   comes up (`crates/rappel-linux/src/portal.rs`).
3. The portal sends `Activated` again for every repeat of a held key.
   rappel takes the first one, and ignores the rest until `Deactivated`
   (`Repeats` in `portal.rs`), so a held hotkey toggles once.
4. Each `Activated` carries an activation token, which the thread sends to
   the main loop as a `Toggle` request (`Event::Request`). The binary
   shows the window with it, and GNOME Shell gives the window the focus
   (`Platform::activate`). On KDE Plasma it carries none
   ([globalshortcuts.cpp](https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/globalshortcuts.cpp#L216-L217)),
   and KWin gives the focus to the new layer surface of the band when it
   first shows
   ([workspace.cpp](https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/workspace.cpp#L918-L938)).

When the user changes or removes the key in GNOME Settings, or in System
Settings on KDE Plasma, the portal sends `ShortcutsChanged`, and rappel
logs the new key, or warns when the portal names none.

Two things take the hotkey away. rappel then logs a warning that only a
custom shortcut that runs `rappel toggle` shows and hides the band, and
keeps running without the hotkey:

- The user cancels the dialog. The portal then refuses the binding,
  and GNOME asks again at rappel's next start. Plasma does not: it stores
  the shortcut without a key, which rappel warns of at each start. The
  user can set one in System Settings and then run `rappel restart`, since
  rappel stops listening to the portal after the refusal
  ([globalshortcuts.cpp](https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/globalshortcuts.cpp#L275-L330)).
- The desktop portal stops, as on a crash, also before it answers.
  rappel does not bind the hotkey again: GNOME's portal backend keeps
  rappel's old session, with its grab of the key, so a new binding, even
  from a new rappel, gets no key presses until the backend stops too
  (vision 8.5).

The portals of Budgie have no GlobalShortcuts. There `rappel install` adds a
custom shortcut on F12 that runs `rappel toggle` (`docs/plans/budgie.md`),
and the compositor starts that command for each press. labwc, the compositor
of Budgie, also starts it for every repeat of a held key, and tells nobody
when the key comes up
([keyboard.c](https://github.com/labwc/labwc/blob/0.9.3/src/input/keyboard.c#L554-L591)).
So rappel finds a held key by the times at which the toggles come (`Hold` in
`crates/rappel-linux/src/hold.rs`), with the delay and the rate that the
compositor gives in `repeat_info`:

1. A toggle that comes about the delay after the last press, from two thirds
   to four thirds of it, may be the first repeat or a new press. So may one
   that comes less than 80 ms after it, as the repeats do when rappel missed
   the first. rappel waits for two and a half repeats, which is 100 ms at
   the 25 repeats a second of labwc, at least 100 ms and at most 250 ms. So
   it finds no held key at four repeats a second or fewer.
2. When another toggle comes meanwhile, the key is held. rappel drops both,
   and each later one until none comes for twice that wait.
3. When none comes, it was a press, and rappel toggles then.

A key that comes up between its first and its second repeat still toggles
twice. Where the compositor gives a rate of 0, as GNOME Shell (part 6) and
KWin do
([keyboard.cpp](https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland/keyboard.cpp#L72-L84)),
rappel takes every toggle.

The same toggle comes from `rappel toggle`, which a custom shortcut of
GNOME can run in place of the portal's (vision 8.5). That process calls
`Toggle` on the name `io.rbk.rappel`, which the running rappel owns on the
session bus, with the token of its environment if it has one, and exits
(`forward` in `crates/rappel-linux/src/instance.rs`). The running rappel
answers the call, then hands the request to the main loop as the hotkey's
(`claim` in the same file), where the repeats of a held key are dropped. A
custom shortcut passes no token, so a band that shows behind another window
gets a new window, which GNOME Shell gives the focus (vision 8.4). When no rappel runs, the session bus starts
`rappel run` through rappel's D-Bus service file, by way of its
systemd user unit where the bus can, and hands it the call.

## One key press, step by step

Shift, then a, on GNOME 50 or 51 with a US layout, while the shell waits
for a command:

```mermaid
sequenceDiagram
    participant Kernel as Linux kernel
    participant Shell as GNOME Shell
    participant Linux as rappel-linux
    participant Main as rappel main loop
    participant VT as rappel-vt
    Kernel->>Shell: KEY_LEFTSHIFT down
    Shell->>Linux: key 42 pressed
    Linux->>Main: KeyEvent LeftShift, Press, mods Shift
    Shell->>Linux: modifiers: Shift depressed
    Linux->>Linux: set the state: Shift on
    Kernel->>Shell: KEY_A down
    Shell->>Linux: key 30 pressed
    Linux->>Linux: keysym A at the second level, no compose sequence
    Linux->>Main: KeyEvent a, Press, text A, mods Shift
    Main->>VT: encode_key
    VT-->>Main: the byte of A
    Main->>Main: queue it for the IO thread and the PTY
    Kernel->>Shell: KEY_A up
    Shell->>Linux: key 30 released
    Linux->>Main: KeyEvent a, Release, mods Shift
```

## The main types

```mermaid
classDiagram
    class Platform {
        <<rappel-linux>>
        +dispatch(timeout) Vec~Event~
        +bind_hotkey(shortcut)
    }
    class Event {
        <<rappel-linux>>
        Key(KeyEvent)
        Preedit(preedit)
        Committed(text)
        Focus(bool)
        Request(request, token)
    }
    class KeyboardEvents {
        <<rappel-linux>>
        the handler of wl_keyboard events
    }
    class Keys {
        <<rappel-linux>>
        +read_keymap(file, size)
        +set_modifiers(depressed, latched, locked, group)
        +set_repeat(rate, delay)
        +press(code) Option~KeyEvent~
        +repeat(code) Option~KeyEvent~
        +release(code) Option~KeyEvent~
        +leave()
    }
    class Repeat {
        <<rappel-linux>>
        +press(keys, code, tick) Option~KeyEvent~
        +release(keys, code) Option~KeyEvent~
        +stop()
    }
    class Layout {
        <<rappel-linux>>
        keymap
        state
        modifiers
    }
    class Ime {
        <<rappel-linux>>
        +update(wanted) bool
        +done() applied
    }
    class KeyEvent {
        <<rappel-vt>>
    }
    class Terminal {
        <<rappel-vt>>
        +encode_key(event, out)
    }
    Platform ..> Event : gives
    Ime ..> Event : preedit and text
    KeyboardEvents ..> Keys : feeds
    KeyboardEvents ..> Repeat : passes presses and releases
    Repeat ..> Keys : passes presses and releases
    Keys *-- Layout : from the keymap
    Keys ..> KeyEvent : builds
    Event *-- KeyEvent
    Terminal ..> KeyEvent : encodes
```

- `KeyboardEvents` takes the `wl_keyboard` events in
  `crates/rappel-linux/src/wayland.rs` and hands them to `Keys` and
  `Repeat`.
- `Keys` holds the xkbcommon context, the compose state, the `Layout` of
  the current keymap, the keys it saw pressed, and the repeat rate.
- `Ime` holds the text input of the seat in
  `crates/rappel-linux/src/text_input.rs`: what rappel last enabled, and
  the preedit and the text that wait for `done`. `TextInputEvents` in
  `wayland.rs` hands it the events of text input.
- `Layout` holds the keymap, the state that mirrors GNOME Shell's, and the
  real modifiers under each modifier of the protocol.
- `Terminal` keeps the modes and the kitty flags that decide the encoding.

The rules that this code keeps are in the `AGENTS.md` files of
`rappel-linux` and `rappel-vt`, and in the root `AGENTS.md`, which forbids
unsafe code outside `rappel-unsafe` and any log of what the user types.

## Read next

- `docs/sequences.md`, "Keys" and "The kitty keyboard protocol", for every
  byte that a key sends.
- `docs/plans/terminal.md`: steps 6, 12 and 13, and the decision table,
  for the reasons and their sources.
- Vision 7 for the threads, 8.5 for the hotkey, and 11 for the terminal
  core.
- The [kitty keyboard protocol](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1)
  and the [wl_keyboard](https://wayland.app/protocols/wayland#wl_keyboard)
  interface.
- `docs/rendering.md` for what happens on screen after a key.
- `docs/plans/daily.md`, step 10, for input methods.
