use std::{
    cmp::Reverse,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use rappel_linux::Target;
use rappel_store::TabId;
use rappel_text::Error;
use rappel_ui::{Area, Fonts, Label, Popup, TooltipView};
use rappel_vt::{Key, KeyAction, KeyEvent, KeypadKey, Mods, PickKind, PickText};

use crate::{io::Grid, links, tab::Tab};

const LOOKUP: Duration = Duration::from_millis(100);
const LETTERS: [char; 26] = [
    'a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'b', 'c', 'e', 'i', 'm', 'n', 'o', 'p', 'q', 'r',
    't', 'u', 'v', 'w', 'x', 'y', 'z',
];

#[derive(Default)]
pub struct Picker {
    open: Option<Open>,
    tooltip: TooltipView,
    looking: Arc<AtomicBool>,
}

struct Open {
    tab: TabId,
    pane: u32,
    grid: Grid,
    choices: Vec<Choice>,
    typed: String,
    shown: Option<usize>,
    stale_ctrl: bool,
    stale_shift: bool,
}

#[derive(Debug, PartialEq)]
struct Choice {
    text: PickText,
    label: String,
    path: Option<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub enum Picked {
    Copy(String),
    Type(String),
    Open(Target),
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Changed,
    Closed,
    Picked(Picked),
}

impl Picker {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn holds(&self, tab: TabId, pane: u32) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.tab == tab && open.pane == pane)
    }

    pub fn open(&mut self, tab: &mut Tab, held: Mods) -> bool {
        let id = tab.id;
        let pane = tab.pane_mut();
        let Some(texts) = pane
            .io
            .snapshot_with(&mut pane.snapshot, |terminal| terminal.pick_texts())
        else {
            return false;
        };
        pane.snapshot.reorder();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let dir = std::fs::read_link(format!("/proc/{}/cwd", pane.pid)).ok();
        let paths: Vec<(usize, PathBuf)> = texts
            .iter()
            .enumerate()
            .filter(|(_, text)| text.kind == PickKind::Path)
            .filter_map(|(at, text)| {
                Some((at, resolve(&text.text, home.as_deref(), dir.as_deref())?))
            })
            .collect();
        let found = lookup(paths.clone(), LOOKUP, &self.looking);
        let paths = paths.into_iter().filter(|(at, _)| found.contains(at));
        let choices = choose(texts, paths.collect());
        if choices.is_empty() {
            return false;
        }
        self.open = Some(Open {
            tab: id,
            pane: pane.pid,
            grid: pane.grid,
            choices,
            typed: String::new(),
            shown: None,
            stale_ctrl: held.contains(Mods::CTRL),
            stale_shift: held.contains(Mods::SHIFT),
        });
        true
    }

    pub fn close(&mut self) -> bool {
        self.open.take().is_some()
    }

    pub fn check(&mut self, tab: Option<&Tab>) -> bool {
        let Some(open) = &self.open else {
            return false;
        };
        let pane = tab.filter(|tab| tab.id == open.tab).map(Tab::pane);
        let kept = pane.is_some_and(|pane| pane.pid == open.pane && pane.grid == open.grid);
        !kept && self.close()
    }

    pub fn labels(&self, tab: TabId, pane: u32) -> Vec<Label> {
        let Some(open) = self.open.as_ref().filter(|_| self.holds(tab, pane)) else {
            return Vec::new();
        };
        open.choices
            .iter()
            .enumerate()
            .filter(|&(at, choice)| match open.shown {
                Some(shown) => shown == at,
                None => choice.label.starts_with(&open.typed),
            })
            .map(|(_, choice)| Label {
                row: choice.text.row,
                col: choice.text.col,
                text: choice.label[open.typed.len()..].to_owned(),
            })
            .collect()
    }

    pub fn key(&mut self, event: &KeyEvent, hostname: &str) -> Option<Outcome> {
        let open = self.open.as_mut()?;
        open.stale_ctrl &= event.mods.contains(Mods::CTRL);
        open.stale_shift &= event.mods.contains(Mods::SHIFT);
        if !matches!(event.action, KeyAction::Press | KeyAction::Repeat) {
            return None;
        }
        match event.key {
            Key::Escape => {
                self.open = None;
                return Some(Outcome::Closed);
            }
            Key::Enter | Key::Keypad(KeypadKey::Enter) => {
                let shown = open.shown?;
                let target = open.choices[shown].text.target.clone();
                self.open = None;
                let target = target.and_then(|uri| links::target(&uri, hostname));
                return Some(target.map_or(Outcome::Closed, |target| {
                    Outcome::Picked(Picked::Open(target))
                }));
            }
            Key::Backspace => {
                open.shown = None;
                return open.typed.pop().map(|_| Outcome::Changed);
            }
            _ => {}
        }
        if [Mods::ALT, Mods::SUPER, Mods::HYPER, Mods::META]
            .iter()
            .any(|&held| event.mods.contains(held))
        {
            return None;
        }
        let letter = match event.key {
            Key::Char(typed) if typed.is_ascii() => Some(typed.to_ascii_lowercase()),
            _ => event.base.map(|base| base.to_ascii_lowercase()),
        }
        .filter(char::is_ascii_lowercase)?;
        let mut typed = open.typed.clone();
        typed.push(letter);
        if !open
            .choices
            .iter()
            .any(|choice| choice.label.starts_with(&typed))
        {
            return None;
        }
        open.shown = None;
        let Some(at) = open.choices.iter().position(|choice| choice.label == typed) else {
            open.typed = typed;
            return Some(Outcome::Changed);
        };
        let choice = &open.choices[at];
        let text = choice.text.text.clone();
        let ctrl = event.mods.contains(Mods::CTRL) && !open.stale_ctrl;
        let shift = event.mods.contains(Mods::SHIFT) && !open.stale_shift;
        let picked = match (ctrl, shift) {
            (false, false) => Picked::Copy(text),
            (false, true) => Picked::Type(text),
            (true, _) => match choice.text.kind {
                PickKind::Link => {
                    open.typed = typed;
                    open.shown = Some(at);
                    return Some(Outcome::Changed);
                }
                PickKind::Url => {
                    let target = choice.text.target.as_deref();
                    let target = target.and_then(|uri| links::target(uri, hostname));
                    self.open = None;
                    return Some(target.map_or(Outcome::Closed, |target| {
                        Outcome::Picked(Picked::Open(target))
                    }));
                }
                PickKind::Path => match choice.path.clone() {
                    Some(path) => Picked::Open(Target::File(path)),
                    None => {
                        self.open = None;
                        return Some(Outcome::Closed);
                    }
                },
                PickKind::Hash => {
                    self.open = None;
                    return Some(Outcome::Closed);
                }
            },
        };
        self.open = None;
        Some(Outcome::Picked(picked))
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        (place, cell): (Area, (u32, u32)),
    ) -> Result<Option<Popup<'_>>, Error> {
        let Some(open) = &self.open else {
            return Ok(None);
        };
        let Some(choice) = open.shown.map(|shown| &open.choices[shown]) else {
            return Ok(None);
        };
        let Some(target) = &choice.text.target else {
            return Ok(None);
        };
        let x = place.x + i32::from(choice.text.col) * cell.0 as i32;
        let y = place.y + (i32::from(choice.text.row) + 1) * cell.1 as i32;
        self.tooltip.show(target, (x, y));
        self.tooltip.popup(fonts, scale, place).map(Some)
    }
}

fn resolve(text: &str, home: Option<&Path>, dir: Option<&Path>) -> Option<PathBuf> {
    let path = text.split(':').next()?;
    if let Some(rest) = path.strip_prefix("~/") {
        return Some(home?.join(rest));
    }
    let path = Path::new(path);
    match path.is_absolute() {
        true => Some(path.to_owned()),
        false => Some(dir?.join(path)),
    }
}

fn lookup(paths: Vec<(usize, PathBuf)>, wait: Duration, looking: &Arc<AtomicBool>) -> Vec<usize> {
    if paths.is_empty() {
        return Vec::new();
    }
    if looking.swap(true, Ordering::AcqRel) {
        tracing::info!(
            "the paths of an earlier quick pick are still being looked up, so it offers none"
        );
        return Vec::new();
    }
    let (send, receive) = mpsc::channel();
    let done = Arc::clone(looking);
    let spawned = thread::Builder::new()
        .name("pick".to_owned())
        .spawn(move || {
            for (at, path) in paths {
                if path.exists() && send.send(at).is_err() {
                    break;
                }
            }
            done.store(false, Ordering::Release);
        });
    if let Err(error) = spawned {
        looking.store(false, Ordering::Release);
        tracing::warn!(%error, "cannot start the thread that looks up the paths of quick pick, so it offers none");
        return Vec::new();
    }
    let deadline = Instant::now() + wait;
    let mut found = Vec::new();
    while let Ok(at) = receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        found.push(at);
    }
    found
}

fn choose(texts: Vec<PickText>, paths: Vec<(usize, PathBuf)>) -> Vec<Choice> {
    let kept: Vec<(usize, PathBuf)> = paths;
    let inside_path = |text: &PickText| {
        kept.iter().any(|(at, _)| {
            let path = &texts[*at];
            let end = usize::from(path.col) + path.text.chars().count();
            path.row == text.row && (usize::from(path.col)..end).contains(&usize::from(text.col))
        })
    };
    let mut choices: Vec<Choice> = Vec::new();
    for (at, text) in texts.iter().enumerate() {
        let path = kept
            .iter()
            .find(|(found, _)| *found == at)
            .map(|(_, path)| path.clone());
        let offered = match text.kind {
            PickKind::Path => path.is_some(),
            PickKind::Hash => !inside_path(text),
            PickKind::Link | PickKind::Url => true,
        };
        if offered {
            choices.push(Choice {
                text: text.clone(),
                label: String::new(),
                path,
            });
        }
    }
    choices.sort_by_key(|choice| (Reverse(choice.text.row), choice.text.col));
    let labels = labels(choices.len());
    choices.truncate(labels.len());
    for (choice, label) in choices.iter_mut().zip(labels) {
        choice.label = label;
    }
    choices
}

fn labels(count: usize) -> Vec<String> {
    let letters = LETTERS.len();
    if count <= letters {
        return LETTERS[..count].iter().map(char::to_string).collect();
    }
    let singles = ((letters * letters).saturating_sub(count) / (letters - 1)).min(letters);
    let mut labels: Vec<String> = LETTERS[..singles].iter().map(char::to_string).collect();
    for first in &LETTERS[singles..] {
        for second in LETTERS {
            labels.push(format!("{first}{second}"));
        }
    }
    labels.truncate(count);
    labels
}

#[cfg(test)]
mod tests {
    use rappel_vt::ModifierKey;

    use super::*;

    fn text(kind: PickKind, text: &str, row: u16, col: u16) -> PickText {
        PickText {
            kind,
            text: text.to_owned(),
            target: None,
            row,
            col,
        }
    }

    // Exercises the labels: one letter each while the letters suffice,
    // from the home row first, then one letter for the nearest texts and
    // two for the rest, so that no label starts another, and no more than
    // two letters can tell apart.
    // Simulates 3, 26, 27, 100 and 1000 texts.
    #[test]
    fn gives_short_labels_that_start_no_other() {
        assert_eq!(labels(3), ["a", "s", "d"]);
        assert_eq!(labels(26).concat(), "asdfghjklbceimnopqrtuvwxyz");
        for count in [27, 100, 1000] {
            let given = labels(count);
            assert_eq!(given.len(), count.min(26 * 26), "{count}");
            // Single letters come first, and no label starts another.
            let singles = given.iter().take_while(|label| label.len() == 1).count();
            assert!(given[singles..].iter().all(|label| label.len() == 2));
            for (at, label) in given.iter().enumerate() {
                let starts = |other: &String| other != label && other.starts_with(label.as_str());
                assert!(!given.iter().any(starts), "{count}: {label} at {at}");
            }
        }
        // 27 texts keep 25 single letters, and 2 of the two-letter labels.
        let given = labels(27);
        assert_eq!(given[24..], ["y", "za", "zs"]);
    }

    // Exercises the texts that get labels: paths only when they exist,
    // hashes unless they lie in a path that exists, and the shortest
    // labels for the texts nearest to the bottom.
    // Simulates a screen with a URL, a path that exists with a hash in it,
    // a path that does not exist with a hash in it, and a hash alone.
    #[test]
    fn labels_the_texts_nearest_to_the_bottom_first() {
        let texts = vec![
            text(PickKind::Url, "https://gnome.org", 0, 0),
            text(PickKind::Path, "target/1a2b3c4", 1, 0),
            text(PickKind::Hash, "1a2b3c4", 1, 7),
            text(PickKind::Path, "gone/5d6e7f8", 2, 0),
            text(PickKind::Hash, "5d6e7f8", 2, 5),
            text(PickKind::Hash, "9a8b7c6", 2, 20),
        ];
        let found = vec![(1, PathBuf::from("/work/target/1a2b3c4"))];
        let chosen: Vec<(String, String)> = choose(texts, found)
            .into_iter()
            .map(|choice| (choice.text.text, choice.label))
            .collect();
        let expected: Vec<(String, String)> = [
            ("5d6e7f8", "a"),
            ("9a8b7c6", "s"),
            ("target/1a2b3c4", "d"),
            ("https://gnome.org", "f"),
        ]
        .iter()
        .map(|&(text, label)| (text.to_owned(), label.to_owned()))
        .collect();
        assert_eq!(chosen, expected);
    }

    fn picking(choices: Vec<Choice>) -> (Picker, TabId) {
        let tab = TabId::new();
        let open = Open {
            tab,
            pane: 7,
            grid: Grid {
                cols: 80,
                rows: 24,
                cell: (10, 20),
            },
            choices,
            typed: String::new(),
            shown: None,
            stale_ctrl: false,
            stale_shift: false,
        };
        let picker = Picker {
            open: Some(open),
            ..Picker::default()
        };
        (picker, tab)
    }

    fn press(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent {
            key,
            action: KeyAction::Press,
            mods,
            consumed: Mods::default(),
            text: String::new(),
            base: None,
        }
    }

    fn choice(kind: PickKind, shown: &str, target: Option<&str>, label: &str) -> Choice {
        Choice {
            text: PickText {
                target: target.map(str::to_owned),
                ..text(kind, shown, 0, 0)
            },
            label: label.to_owned(),
            path: (kind == PickKind::Path)
                .then(|| PathBuf::from("/work").join(shown.split(':').next().unwrap_or(shown))),
        }
    }

    // Exercises the modifiers held from the key that opened the pick: they
    // count for a label only once released, so that a label typed while
    // they are still down copies its text, and one typed with a modifier
    // pressed again acts on it.
    // Simulates Ctrl+Shift+P held down while the label of a path is
    // typed, then Ctrl released and pressed again with Shift still down.
    #[test]
    fn ignores_the_modifiers_left_from_the_key_that_opened_it() {
        let choices = || vec![choice(PickKind::Path, "src/a.rs", None, "a")];
        let both = Mods::CTRL | Mods::SHIFT;
        // Still held from Ctrl+Shift+P, they leave the label to copy.
        let (mut picker, _) = picking(choices());
        let open = picker.open.as_mut().unwrap();
        (open.stale_ctrl, open.stale_shift) = (true, true);
        let key = picker.key(&press(Key::Char('a'), both), "box");
        assert_eq!(
            key,
            Some(Outcome::Picked(Picked::Copy("src/a.rs".to_owned())))
        );
        // Ctrl released, with Shift still down, then pressed again: the
        // label opens the path, and Shift still counts for nothing.
        let (mut picker, _) = picking(choices());
        let open = picker.open.as_mut().unwrap();
        (open.stale_ctrl, open.stale_shift) = (true, true);
        let released = KeyEvent {
            action: KeyAction::Release,
            ..press(Key::Modifier(ModifierKey::LeftControl), Mods::SHIFT)
        };
        assert_eq!(picker.key(&released, "box"), None);
        let opened = Picked::Open(Target::File(PathBuf::from("/work/src/a.rs")));
        let key = picker.key(&press(Key::Char('a'), both), "box");
        assert_eq!(key, Some(Outcome::Picked(opened)));
    }

    // Exercises the keys of quick pick: a label alone copies its text,
    // with Shift types it, and with Ctrl opens it; the first letter of a
    // two-letter label leaves only the labels that start with it, showing
    // the rest of each, and Backspace takes it back; a letter that starts
    // no label does nothing; a link of OSC 8 shows its target on Ctrl and
    // opens on Enter; Escape closes.
    // Simulates a pick over a path, a URL with two-letter labels, and a
    // link of OSC 8, and the keys a user presses.
    #[test]
    fn takes_a_text_by_its_label() {
        let choices = || {
            vec![
                choice(PickKind::Path, "src/a.rs:3", None, "a"),
                choice(
                    PickKind::Url,
                    "https://gnome.org",
                    Some("https://gnome.org"),
                    "sa",
                ),
                choice(PickKind::Link, "docs", Some("https://x.org/d"), "ss"),
            ]
        };
        let none = Mods::default();
        // The label alone copies, with Shift it types, with Ctrl it opens
        // the path without its line.
        for (mods, picked) in [
            (none, Picked::Copy("src/a.rs:3".to_owned())),
            (Mods::SHIFT, Picked::Type("src/a.rs:3".to_owned())),
            (
                Mods::CTRL,
                Picked::Open(Target::File(PathBuf::from("/work/src/a.rs"))),
            ),
        ] {
            let (mut picker, _) = picking(choices());
            let key = picker.key(&press(Key::Char('a'), mods), "box");
            assert_eq!(key, Some(Outcome::Picked(picked)));
            assert!(!picker.is_open());
        }
        let (mut picker, tab) = picking(choices());
        // A letter that starts no label does nothing.
        assert_eq!(picker.key(&press(Key::Char('q'), none), "box"), None);
        // The first letter leaves the labels that start with it, showing
        // the rest of each; Backspace takes it back.
        assert_eq!(
            picker.key(&press(Key::Char('s'), none), "box"),
            Some(Outcome::Changed)
        );
        let rest: Vec<String> = picker
            .labels(tab, 7)
            .into_iter()
            .map(|label| label.text)
            .collect();
        assert_eq!(rest, ["a", "s"]);
        assert_eq!(picker.labels(tab, 8), []);
        assert_eq!(
            picker.key(&press(Key::Backspace, none), "box"),
            Some(Outcome::Changed)
        );
        assert_eq!(picker.labels(tab, 7).len(), 3);
        // Ctrl on the link shows its target, and Enter opens it.
        picker.key(&press(Key::Char('s'), none), "box");
        assert_eq!(
            picker.key(&press(Key::Char('s'), Mods::CTRL), "box"),
            Some(Outcome::Changed)
        );
        assert!(picker.is_open());
        let opened = Picked::Open(Target::Uri("https://x.org/d".to_owned()));
        let key = press(Key::Enter, none);
        assert_eq!(picker.key(&key, "box"), Some(Outcome::Picked(opened)));
        // Escape closes a pick.
        let (mut picker, _) = picking(choices());
        assert_eq!(
            picker.key(&press(Key::Escape, none), "box"),
            Some(Outcome::Closed)
        );
        assert!(!picker.is_open());
    }

    // Exercises the paths that quick pick looks up: from the home
    // directory, from the root, and from the working directory of the
    // pane, without the line and the column.
    // Simulates the paths of a compiler message, a dot file and a system
    // file, with and without a working directory.
    #[test]
    fn resolves_paths_from_the_home_and_the_working_directory() {
        let home = Some(Path::new("/home/u"));
        let dir = Some(Path::new("/work"));
        let resolved = |text| resolve(text, home, dir);
        assert_eq!(
            resolved("~/.bashrc"),
            Some(PathBuf::from("/home/u/.bashrc"))
        );
        assert_eq!(resolved("/etc/hosts:3"), Some(PathBuf::from("/etc/hosts")));
        assert_eq!(
            resolved("src/main.rs:12:5"),
            Some(PathBuf::from("/work/src/main.rs"))
        );
        assert_eq!(resolve("src/a.rs", home, None), None);
        assert_eq!(resolve("~/a", None, dir), None);
    }

    // Exercises the lookups: the paths that exist are found, a lookup
    // that takes longer than its wait finds nothing more, and none starts
    // while the thread of an earlier one still runs.
    // Simulates a directory of the build that exists, a path that does
    // not, a lookup that still runs, and a wait of nothing.
    #[test]
    fn finds_the_paths_that_exist_in_time() {
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let paths = vec![(0, here.join("src")), (1, here.join("missing"))];
        let looking = Arc::new(AtomicBool::new(false));
        assert_eq!(
            lookup(paths.clone(), Duration::from_secs(10), &looking),
            [0]
        );
        assert!(!looking.load(Ordering::Acquire));
        // While an earlier lookup runs, a new one finds nothing and starts
        // no thread, so the flag stays as that lookup left it.
        looking.store(true, Ordering::Release);
        assert!(lookup(paths.clone(), Duration::from_secs(10), &looking).is_empty());
        assert!(looking.load(Ordering::Acquire));
        looking.store(false, Ordering::Release);
        assert!(lookup(paths, Duration::ZERO, &looking).len() <= 1);
    }
}
