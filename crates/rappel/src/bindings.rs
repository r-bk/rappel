use std::ops::RangeInclusive;

use rappel_config::{Group, Node};
use rappel_linux::key_named;
use rappel_ui::SearchToggle;
use rappel_vt::{Key, KeyAction, KeyEvent, KeypadKey, Mods, Terminal};

const MODS: [(&str, Mods); 4] = [
    ("Ctrl", Mods::CTRL),
    ("Shift", Mods::SHIFT),
    ("Alt", Mods::ALT),
    ("Super", Mods::SUPER),
];
const HELD: [Mods; 6] = [
    Mods::CTRL,
    Mods::SHIFT,
    Mods::ALT,
    Mods::SUPER,
    Mods::HYPER,
    Mods::META,
];
const KEYS: &str = "a key, such as \"Ctrl+Shift+T\"";
const UNBOUND: &str = "a key, such as \"Ctrl+Shift+T\", or \"all\"";
const ACTION: &str = "bind takes one action in its block, such as { new-tab }";
const PLACES: RangeInclusive<i64> = 1..=99;
const ACTIONS: [(&str, Binding); 32] = [
    ("copy", Binding::Copy),
    ("copy-last-output", Binding::CopyLastOutput),
    ("paste", Binding::Paste),
    ("paste-selection", Binding::PasteSelection),
    ("new-tab", Binding::NewTab),
    ("close-tab", Binding::CloseTab),
    ("previous-tab", Binding::PreviousTab),
    ("next-tab", Binding::NextTab),
    ("move-tab-left", Binding::MoveTabLeft),
    ("move-tab-right", Binding::MoveTabRight),
    ("tab-list", Binding::TabList),
    ("rename-tab", Binding::RenameTab),
    ("split-right", Binding::SplitRight),
    ("split-down", Binding::SplitDown),
    ("close-pane", Binding::ClosePane),
    ("focus-pane-left", Binding::FocusPaneLeft),
    ("focus-pane-right", Binding::FocusPaneRight),
    ("focus-pane-up", Binding::FocusPaneUp),
    ("focus-pane-down", Binding::FocusPaneDown),
    ("scroll-page-up", Binding::ScrollPageUp),
    ("scroll-page-down", Binding::ScrollPageDown),
    ("scroll-line-up", Binding::ScrollLineUp),
    ("scroll-line-down", Binding::ScrollLineDown),
    ("scroll-to-top", Binding::ScrollToTop),
    ("scroll-to-bottom", Binding::ScrollToBottom),
    ("scroll-to-previous-prompt", Binding::ScrollToPreviousPrompt),
    ("scroll-to-next-prompt", Binding::ScrollToNextPrompt),
    ("search", Binding::Search),
    ("pick", Binding::Pick),
    ("copy-mode", Binding::CopyMode),
    ("next-tab-that-needs-you", Binding::NextTabThatNeedsYou),
    ("toggle-system-monitor", Binding::ToggleSystemMonitor),
];
const DEFAULTS: [(&str, Binding); 41] = [
    ("Ctrl+Shift+C", Binding::Copy),
    ("Ctrl+Shift+L", Binding::CopyLastOutput),
    ("Ctrl+Shift+V", Binding::Paste),
    ("Shift+Insert", Binding::PasteSelection),
    ("Ctrl+Shift+T", Binding::NewTab),
    ("Ctrl+Shift+W", Binding::CloseTab),
    ("Ctrl+Page_Up", Binding::PreviousTab),
    ("Ctrl+Page_Down", Binding::NextTab),
    ("Ctrl+Shift+Page_Up", Binding::MoveTabLeft),
    ("Ctrl+Shift+Page_Down", Binding::MoveTabRight),
    ("Alt+1", Binding::Tab(0)),
    ("Alt+2", Binding::Tab(1)),
    ("Alt+3", Binding::Tab(2)),
    ("Alt+4", Binding::Tab(3)),
    ("Alt+5", Binding::Tab(4)),
    ("Alt+6", Binding::Tab(5)),
    ("Alt+7", Binding::Tab(6)),
    ("Alt+8", Binding::Tab(7)),
    ("Alt+9", Binding::Tab(8)),
    ("Ctrl+Shift+O", Binding::TabList),
    ("Ctrl+Shift+R", Binding::RenameTab),
    ("Ctrl+Shift+E", Binding::SplitRight),
    ("Ctrl+Shift+D", Binding::SplitDown),
    ("Ctrl+Shift+X", Binding::ClosePane),
    ("Ctrl+Super+Left", Binding::FocusPaneLeft),
    ("Ctrl+Super+Right", Binding::FocusPaneRight),
    ("Ctrl+Super+Up", Binding::FocusPaneUp),
    ("Ctrl+Super+Down", Binding::FocusPaneDown),
    ("Shift+Page_Up", Binding::ScrollPageUp),
    ("Shift+Page_Down", Binding::ScrollPageDown),
    ("Ctrl+Shift+Up", Binding::ScrollLineUp),
    ("Ctrl+Shift+Down", Binding::ScrollLineDown),
    ("Shift+Home", Binding::ScrollToTop),
    ("Shift+End", Binding::ScrollToBottom),
    ("Ctrl+Shift+Left", Binding::ScrollToPreviousPrompt),
    ("Ctrl+Shift+Right", Binding::ScrollToNextPrompt),
    ("Ctrl+Shift+F", Binding::Search),
    ("Ctrl+Shift+P", Binding::Pick),
    ("Ctrl+Shift+S", Binding::CopyMode),
    ("Ctrl+Shift+A", Binding::NextTabThatNeedsYou),
    ("Ctrl+Shift+M", Binding::ToggleSystemMonitor),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Copy,
    CopyLastOutput,
    Paste,
    PasteSelection,
    NewTab,
    CloseTab,
    PreviousTab,
    NextTab,
    MoveTabLeft,
    MoveTabRight,
    Tab(usize),
    TabList,
    RenameTab,
    SplitRight,
    SplitDown,
    ClosePane,
    FocusPaneLeft,
    FocusPaneRight,
    FocusPaneUp,
    FocusPaneDown,
    ScrollPageUp,
    ScrollPageDown,
    ScrollLineUp,
    ScrollLineDown,
    ScrollToTop,
    ScrollToBottom,
    ScrollToPreviousPrompt,
    ScrollToNextPrompt,
    Search,
    Pick,
    CopyMode,
    NextTabThatNeedsYou,
    ToggleSystemMonitor,
}

impl Binding {
    fn repeats(self) -> bool {
        self.scrolls()
            || matches!(
                self,
                Binding::PreviousTab
                    | Binding::NextTab
                    | Binding::MoveTabLeft
                    | Binding::MoveTabRight
            )
    }

    fn scrolls(self) -> bool {
        matches!(
            self,
            Binding::ScrollPageUp
                | Binding::ScrollPageDown
                | Binding::ScrollLineUp
                | Binding::ScrollLineDown
                | Binding::ScrollToTop
                | Binding::ScrollToBottom
                | Binding::ScrollToPreviousPrompt
                | Binding::ScrollToNextPrompt
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Bound(Binding),
    Held,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKey {
    Close,
    Choose,
    Up,
    Down,
    Erase,
    Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKey {
    Close,
    Older,
    Newer,
    Toggle(SearchToggle),
    Erase,
    Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionKey {
    Cancel,
    Choose,
    Focus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chord {
    mods: Mods,
    key: Key,
}

impl Chord {
    fn parse(text: &str) -> Option<Chord> {
        let mut parts = text.split('+');
        let name = parts.next_back()?;
        let mut mods = Mods::default();
        for part in parts {
            let &(_, held) = MODS.iter().find(|(name, _)| *name == part)?;
            if mods.contains(held) {
                return None;
            }
            mods = mods | held;
        }
        let key = match key_named(name)? {
            Key::Modifier(_) => return None,
            Key::Char(letter) => Key::Char(lowercase(letter)),
            key => key,
        };
        Some(Chord { mods, key })
    }

    fn matches(self, event: &KeyEvent) -> bool {
        let held = HELD
            .into_iter()
            .filter(|&held| event.mods.contains(held))
            .fold(Mods::default(), |all, held| all | held);
        if held != self.mods {
            return false;
        }
        match self.key {
            Key::Char(digit) if digit.is_ascii_digit() => event.base == Some(digit),
            Key::Char(letter) if letter.is_ascii() => {
                let typed = match event.key {
                    Key::Char(typed) if typed.is_ascii() => Some(typed.to_ascii_lowercase()),
                    _ => event.base,
                };
                typed == Some(letter)
            }
            key => event.key == key,
        }
    }
}

enum Unbound {
    All,
    Key(Chord),
}

#[derive(Clone, Debug)]
pub struct KeyMap(Vec<(Chord, Binding)>);

impl Default for KeyMap {
    fn default() -> Self {
        KeyMap(defaults())
    }
}

impl PartialEq for KeyMap {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().all(|entry| other.0.contains(entry))
    }
}

impl KeyMap {
    pub fn read(root: &Group<'_>) -> KeyMap {
        let keys = root.group("keys");
        let defaults = defaults();
        let mut map = defaults.clone();
        for node in keys.nodes("unbind") {
            refuse_children(&node);
            match key_of(&node, UNBOUND, unbound) {
                Some((Unbound::All, _)) => map.clear(),
                Some((Unbound::Key(chord), text)) => {
                    if defaults.iter().any(|&(bound, _)| bound == chord) {
                        map.retain(|&(bound, _)| bound != chord);
                    } else {
                        node.report(format!("{text} has no default binding"));
                    }
                }
                None => {}
            }
        }
        let mut bound: Vec<(Chord, Binding, Node<'_>, &str)> = Vec::new();
        for node in keys.nodes("bind") {
            let (Some((chord, text)), Some(action)) =
                (key_of(&node, KEYS, Chord::parse), action(&node))
            else {
                continue;
            };
            if let Some(at) = bound.iter().position(|&(earlier, ..)| earlier == chord) {
                let (_, _, earlier, text) = bound.remove(at);
                let kept = node.place();
                earlier.report(format!(
                    "{text} is bound again at {kept}, so this binding is ignored"
                ));
            }
            bound.push((chord, action, node, text));
        }
        map.retain(|&(chord, _)| bound.iter().all(|&(other, ..)| other != chord));
        map.extend(bound.into_iter().map(|(chord, action, ..)| (chord, action)));
        KeyMap(map)
    }

    fn find(&self, event: &KeyEvent) -> Option<Binding> {
        let found = self.0.iter().rev().find(|(chord, _)| chord.matches(event));
        found.map(|&(_, action)| action)
    }
}

#[derive(Default)]
pub struct Bindings {
    map: KeyMap,
    held: Option<(Key, Binding)>,
}

impl Bindings {
    pub fn new(map: KeyMap) -> Bindings {
        Bindings { map, held: None }
    }

    pub fn set_map(&mut self, map: KeyMap) {
        self.map = map;
    }

    pub fn take(&mut self, event: &KeyEvent, normal: impl FnOnce() -> bool) -> Option<Taken> {
        let held = self.held.filter(|&(key, _)| key == event.key);
        match event.action {
            KeyAction::Press => {
                let action = self.map.find(event)?;
                if action.scrolls() && !normal() {
                    return None;
                }
                self.held = Some((event.key, action));
                Some(Taken::Bound(action))
            }
            KeyAction::Repeat => held.map(|(_, action)| {
                if action.repeats() {
                    Taken::Bound(action)
                } else {
                    Taken::Held
                }
            }),
            KeyAction::Release => held.map(|_| {
                self.held = None;
                Taken::Held
            }),
        }
    }
}

pub fn list_key(event: &KeyEvent) -> Option<ListKey> {
    if !matches!(event.action, KeyAction::Press | KeyAction::Repeat) {
        return None;
    }
    match event.key {
        Key::Escape => Some(ListKey::Close),
        Key::Enter | Key::Keypad(KeypadKey::Enter) => Some(ListKey::Choose),
        Key::Up => Some(ListKey::Up),
        Key::Down => Some(ListKey::Down),
        Key::Backspace => Some(ListKey::Erase),
        _ => {
            let held = [Mods::CTRL, Mods::ALT, Mods::SUPER, Mods::HYPER, Mods::META];
            let chord = held.into_iter().any(|held| event.mods.contains(held));
            (!event.text.is_empty() && !chord).then_some(ListKey::Type)
        }
    }
}

pub fn search_key(event: &KeyEvent) -> Option<SearchKey> {
    if !matches!(event.action, KeyAction::Press | KeyAction::Repeat) {
        return None;
    }
    let held = HELD
        .into_iter()
        .filter(|&held| event.mods.contains(held))
        .fold(Mods::default(), |all, held| all | held);
    let letter = match event.key {
        Key::Char(typed) if typed.is_ascii() => Some(typed.to_ascii_lowercase()),
        _ => event.base,
    };
    let shift = Mods::SHIFT;
    match (event.key, letter) {
        (Key::Escape, _) => Some(SearchKey::Close),
        (Key::Enter | Key::Keypad(KeypadKey::Enter), _) if held == Mods::default() => {
            Some(SearchKey::Older)
        }
        (Key::Enter | Key::Keypad(KeypadKey::Enter), _) if held == shift => Some(SearchKey::Newer),
        (_, Some('g')) if held == Mods::CTRL => Some(SearchKey::Older),
        (_, Some('g')) if held == Mods::CTRL | shift => Some(SearchKey::Newer),
        (_, Some('c')) if held == Mods::ALT => Some(SearchKey::Toggle(SearchToggle::MatchCase)),
        (_, Some('w')) if held == Mods::ALT => Some(SearchKey::Toggle(SearchToggle::WholeWords)),
        (_, Some('r')) if held == Mods::ALT => Some(SearchKey::Toggle(SearchToggle::Regex)),
        (Key::Backspace, _) => Some(SearchKey::Erase),
        _ => {
            let chord = [Mods::CTRL, Mods::ALT, Mods::SUPER, Mods::HYPER, Mods::META];
            let chord = chord.into_iter().any(|held| event.mods.contains(held));
            (!event.text.is_empty() && !chord).then_some(SearchKey::Type)
        }
    }
}

pub fn question_key(event: &KeyEvent) -> Option<QuestionKey> {
    match (event.action, event.key) {
        (KeyAction::Press | KeyAction::Repeat, Key::Escape) => Some(QuestionKey::Cancel),
        (KeyAction::Press, Key::Enter | Key::Keypad(KeypadKey::Enter) | Key::Char(' ')) => {
            Some(QuestionKey::Choose)
        }
        (KeyAction::Press | KeyAction::Repeat, Key::Tab | Key::Left | Key::Right) => {
            Some(QuestionKey::Focus)
        }
        _ => None,
    }
}

pub fn scroll(binding: Binding, terminal: &mut Terminal) -> bool {
    let before = (terminal.view_offset(), terminal.view_fraction());
    let page = usize::from(terminal.rows());
    match binding {
        Binding::ScrollPageUp => terminal.scroll_view_up(page),
        Binding::ScrollPageDown => terminal.scroll_view_down(page),
        Binding::ScrollLineUp => terminal.scroll_view_up(1),
        Binding::ScrollLineDown => terminal.scroll_view_down(1),
        Binding::ScrollToTop => terminal.scroll_view_up(usize::MAX),
        Binding::ScrollToBottom => terminal.scroll_view_to_bottom(),
        Binding::ScrollToPreviousPrompt => terminal.scroll_view_to_previous_prompt(),
        Binding::ScrollToNextPrompt => terminal.scroll_view_to_next_prompt(),
        _ => {}
    }
    (terminal.view_offset(), terminal.view_fraction()) != before
}

fn defaults() -> Vec<(Chord, Binding)> {
    DEFAULTS
        .iter()
        .filter_map(|&(text, action)| Some((Chord::parse(text)?, action)))
        .collect()
}

fn lowercase(letter: char) -> char {
    let mut lower = letter.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(lower), None) => lower,
        _ => letter,
    }
}

fn unbound(text: &str) -> Option<Unbound> {
    match text {
        "all" => Some(Unbound::All),
        _ => Chord::parse(text).map(Unbound::Key),
    }
}

fn key_of<'a, T>(
    node: &Node<'a>,
    wanted: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Option<(T, &'a str)> {
    let values = node.values();
    let [value] = values[..] else {
        node.report(format!("{} takes {wanted}", node.name()));
        return None;
    };
    let parsed = value.parsed(wanted, parse)?;
    Some((parsed, value.string()?))
}

fn refuse_children(node: &Node<'_>) {
    for child in node.children() {
        child.report(format!(
            "{} is not a setting of {}",
            child.name(),
            node.name()
        ));
    }
}

fn action(bind: &Node<'_>) -> Option<Binding> {
    let children = bind.children();
    let [node] = children[..] else {
        bind.report(ACTION);
        return None;
    };
    refuse_children(&node);
    let name = node.name();
    let values = node.values();
    if name == "switch-tab" {
        let (start, end) = PLACES.into_inner();
        let [value] = values[..] else {
            node.report(format!(
                "switch-tab takes a whole number from {start} to {end}"
            ));
            return None;
        };
        let place = value.integer(PLACES)?;
        return Some(Binding::Tab(usize::try_from(place - 1).ok()?));
    }
    let Some(&(_, action)) = ACTIONS.iter().find(|(known, _)| *known == name) else {
        node.report(format!("{name} is not an action"));
        return None;
    };
    if !values.is_empty() {
        node.report(format!("{name} takes no value"));
        return None;
    }
    Some(action)
}

#[cfg(test)]
mod tests {
    use rappel_config::Config;

    use super::*;

    const PROMPT: &str = "\x1b]133;A\x07";

    fn binding(event: &KeyEvent) -> Option<Binding> {
        KeyMap::default().find(event)
    }

    fn key(key: Key, mods: Mods, base: Option<char>) -> KeyEvent {
        KeyEvent {
            key,
            action: KeyAction::Press,
            mods,
            consumed: Mods::SHIFT,
            text: String::new(),
            base,
        }
    }

    // Exercises the keys that copy and paste.
    // Simulates Ctrl+Shift+C and Ctrl+Shift+V, with Caps Lock on, on a
    // Russian layout, whose keys give Cyrillic letters at the places of C
    // and V, and with another modifier held, and Ctrl+C, which goes to the
    // shell.
    #[test]
    fn copies_and_pastes_on_ctrl_shift_c_and_v() {
        let both = Mods::CTRL | Mods::SHIFT;
        let c = Key::Char('c');
        // Ctrl+Shift+C copies and Ctrl+Shift+V pastes.
        assert_eq!(binding(&key(c, both, Some('c'))), Some(Binding::Copy));
        let v = Key::Char('v');
        assert_eq!(binding(&key(v, both, Some('v'))), Some(Binding::Paste));
        // Caps Lock changes nothing.
        let locked = both | Mods::CAPS_LOCK;
        assert_eq!(binding(&key(c, locked, Some('c'))), Some(Binding::Copy));
        // On a Russian layout the keys at the places of C and V do too.
        let es = Key::Char('\u{441}');
        assert_eq!(binding(&key(es, both, Some('c'))), Some(Binding::Copy));
        // With Alt held, or without Shift, the keys go to the shell.
        assert_eq!(binding(&key(c, both | Mods::ALT, Some('c'))), None);
        assert_eq!(binding(&key(c, Mods::CTRL, Some('c'))), None);
        // Other letters go to the shell too.
        assert_eq!(binding(&key(Key::Char('y'), both, Some('y'))), None);
    }

    // Exercises the key that pastes the selection.
    // Simulates Shift+Insert, with Num Lock on, and Insert alone and with
    // other modifiers, which goes to the shell.
    #[test]
    fn pastes_the_selection_on_shift_insert() {
        let insert = |mods| binding(&key(Key::Insert, mods, None));
        // Shift+Insert pastes the selection, and Num Lock changes nothing.
        assert_eq!(insert(Mods::SHIFT), Some(Binding::PasteSelection));
        let locked = Mods::SHIFT | Mods::NUM_LOCK;
        assert_eq!(insert(locked), Some(Binding::PasteSelection));
        // Insert alone, with Ctrl, or with Ctrl and Shift goes to the shell.
        assert_eq!(insert(Mods::default()), None);
        assert_eq!(insert(Mods::CTRL), None);
        assert_eq!(insert(Mods::CTRL | Mods::SHIFT), None);
    }

    // Exercises the comment above the keys group of the text that
    // `rappel config defaults` prints.
    // Simulates a user who reads there which actions, modifiers and tabs
    // a binding takes: the comment says that every action has a binding
    // below it, names every modifier and states the tabs of switch-tab.
    #[test]
    fn binds_every_action_and_names_the_modifiers_and_tabs() {
        // Every action has a default binding.
        for (name, action) in ACTIONS {
            assert!(DEFAULTS.iter().any(|&(_, bound)| bound == action), "{name}");
        }
        // The comment above the keys group names every modifier.
        let comment = crate::settings::comment_above("keys {");
        for (name, _) in MODS {
            assert!(comment.contains(name), "{name}");
        }
        // It states the tabs that switch-tab takes.
        let (first, last) = PLACES.into_inner();
        let tabs = format!("from {first} to {last}");
        assert!(comment.contains(&tabs), "{comment}");
    }

    // Exercises the keys of the panes.
    // Simulates Ctrl+Shift with E, D and X, and the same letters with
    // Ctrl alone, which reach the terminal, and Ctrl+Super with the
    // arrows, and the arrows with Ctrl or Super alone.
    #[test]
    fn takes_the_keys_of_the_panes() {
        let both = Mods::CTRL | Mods::SHIFT;
        let letter = |ch: char, mods| binding(&key(Key::Char(ch), mods, Some(ch)));
        // Ctrl+Shift+E splits to the right, Ctrl+Shift+D down, and
        // Ctrl+Shift+X closes the pane.
        assert_eq!(letter('e', both), Some(Binding::SplitRight));
        assert_eq!(letter('d', both), Some(Binding::SplitDown));
        assert_eq!(letter('x', both), Some(Binding::ClosePane));
        // Without Shift the keys stay with the terminal.
        assert_eq!(letter('e', Mods::CTRL), None);
        assert_eq!(letter('d', Mods::CTRL), None);
        assert_eq!(letter('x', Mods::CTRL), None);
        // Ctrl+Super with an arrow moves the focus to the pane on that
        // side.
        let arrow = |arrow: Key, mods| binding(&key(arrow, mods, None));
        let keys = Mods::CTRL | Mods::SUPER;
        assert_eq!(arrow(Key::Left, keys), Some(Binding::FocusPaneLeft));
        assert_eq!(arrow(Key::Right, keys), Some(Binding::FocusPaneRight));
        assert_eq!(arrow(Key::Up, keys), Some(Binding::FocusPaneUp));
        assert_eq!(arrow(Key::Down, keys), Some(Binding::FocusPaneDown));
        // Ctrl or Super alone with an arrow stays with the terminal.
        assert_eq!(arrow(Key::Left, Mods::CTRL), None);
        assert_eq!(arrow(Key::Left, Mods::SUPER), None);
    }

    // Exercises the keys of the tabs.
    // Simulates Guake's keys for tabs, Alt with a digit on the US and the
    // French layout, where the digits need Shift, and the same keys with
    // a modifier too many.
    #[test]
    fn takes_the_keys_of_the_tabs() {
        let both = Mods::CTRL | Mods::SHIFT;
        let letter = |ch: char, mods| binding(&key(Key::Char(ch), mods, Some(ch)));
        // Ctrl+Shift+T opens a tab, Ctrl+Shift+W closes one,
        // Ctrl+Shift+O opens the tab list and Ctrl+Shift+R renames the
        // tab, as in Guake.
        assert_eq!(letter('t', both), Some(Binding::NewTab));
        assert_eq!(letter('w', both), Some(Binding::CloseTab));
        assert_eq!(letter('o', both), Some(Binding::TabList));
        assert_eq!(letter('r', both), Some(Binding::RenameTab));
        // Ctrl+Shift+F opens the search field, as in Ptyxis.
        assert_eq!(letter('f', both), Some(Binding::Search));
        // Ctrl+Shift+M toggles the system monitor panel.
        assert_eq!(letter('m', both), Some(Binding::ToggleSystemMonitor));
        // Ctrl+Page Up and Down switch tabs, and with Shift move the tab.
        let page = |key, mods| binding(&self::key(key, mods, None));
        assert_eq!(page(Key::PageUp, Mods::CTRL), Some(Binding::PreviousTab));
        assert_eq!(page(Key::PageDown, Mods::CTRL), Some(Binding::NextTab));
        assert_eq!(page(Key::PageUp, both), Some(Binding::MoveTabLeft));
        assert_eq!(page(Key::PageDown, both), Some(Binding::MoveTabRight));
        // Alt+1 to Alt+9 switch to a tab by its place; Alt+0 does not.
        assert_eq!(letter('1', Mods::ALT), Some(Binding::Tab(0)));
        assert_eq!(letter('9', Mods::ALT), Some(Binding::Tab(8)));
        assert_eq!(letter('0', Mods::ALT), None);
        // On the French layout the key at the place of 2 types an e with an
        // acute accent, and its base still switches to the second tab.
        let french = binding(&key(Key::Char('\u{e9}'), Mods::ALT, Some('2')));
        assert_eq!(french, Some(Binding::Tab(1)));
        // With another modifier the keys go to the shell.
        assert_eq!(letter('t', both | Mods::ALT), None);
        assert_eq!(page(Key::PageUp, Mods::CTRL | Mods::ALT), None);
        assert_eq!(letter('1', Mods::ALT | Mods::CTRL), None);
        assert_eq!(letter('1', Mods::ALT | Mods::SUPER), None);
        assert_eq!(page(Key::PageUp, Mods::default()), None);
    }

    // Exercises the keys of the tab list.
    // Simulates Escape, Enter, the arrows, Backspace and letters typed
    // while the list shows, a repeat, a release, and letters typed with
    // Ctrl or Alt.
    #[test]
    fn reads_the_keys_of_the_tab_list() {
        let typed = |key, text: &str, mods, action| {
            list_key(&KeyEvent {
                key,
                action,
                mods,
                consumed: Mods::default(),
                text: text.to_owned(),
                base: None,
            })
        };
        let none = Mods::default();
        let press = KeyAction::Press;
        assert_eq!(typed(Key::Escape, "", none, press), Some(ListKey::Close));
        assert_eq!(typed(Key::Enter, "", none, press), Some(ListKey::Choose));
        let keypad = Key::Keypad(KeypadKey::Enter);
        assert_eq!(typed(keypad, "", none, press), Some(ListKey::Choose));
        assert_eq!(typed(Key::Up, "", none, press), Some(ListKey::Up));
        assert_eq!(typed(Key::Down, "", none, press), Some(ListKey::Down));
        assert_eq!(typed(Key::Backspace, "", none, press), Some(ListKey::Erase));
        // A letter types, with Shift too, and so does its repeat.
        let a = Key::Char('a');
        assert_eq!(typed(a, "a", none, press), Some(ListKey::Type));
        assert_eq!(typed(a, "A", Mods::SHIFT, press), Some(ListKey::Type));
        assert_eq!(typed(a, "a", none, KeyAction::Repeat), Some(ListKey::Type));
        // A release, a letter with Ctrl or Alt, and a key without text do
        // nothing.
        assert_eq!(typed(a, "a", none, KeyAction::Release), None);
        assert_eq!(typed(a, "a", Mods::CTRL, press), None);
        assert_eq!(typed(a, "a", Mods::ALT, press), None);
        assert_eq!(typed(Key::Left, "", none, press), None);
    }

    // Exercises the keys of the question asked before busy tabs close.
    // Simulates Escape, Enter, Space, Tab and the arrows pressed while the
    // question shows, their repeats, and their releases.
    #[test]
    fn reads_the_keys_of_the_question() {
        let typed = |key, action| {
            question_key(&KeyEvent {
                key,
                action,
                mods: Mods::default(),
                consumed: Mods::default(),
                text: String::new(),
                base: None,
            })
        };
        let (press, repeat) = (KeyAction::Press, KeyAction::Repeat);
        // Escape cancels, also when it repeats.
        assert_eq!(typed(Key::Escape, press), Some(QuestionKey::Cancel));
        assert_eq!(typed(Key::Escape, repeat), Some(QuestionKey::Cancel));
        // Enter, the Enter of the keypad and Space choose on a press only,
        // so that a key held from before never answers.
        let keypad = Key::Keypad(KeypadKey::Enter);
        for key in [Key::Enter, keypad, Key::Char(' ')] {
            assert_eq!(typed(key, press), Some(QuestionKey::Choose));
            assert_eq!(typed(key, repeat), None);
        }
        // Tab and the arrows move the focus, also when they repeat.
        for key in [Key::Tab, Key::Left, Key::Right] {
            assert_eq!(typed(key, press), Some(QuestionKey::Focus));
            assert_eq!(typed(key, repeat), Some(QuestionKey::Focus));
        }
        // A release, and any other key, do nothing.
        assert_eq!(typed(Key::Enter, KeyAction::Release), None);
        assert_eq!(typed(Key::Escape, KeyAction::Release), None);
        assert_eq!(typed(Key::Char('y'), press), None);
        assert_eq!(typed(Key::Up, press), None);
    }

    // Exercises the keys of the search field.
    // Simulates Escape, Enter and Ctrl+G with and without Shift, Alt with
    // the letters of the options, on a US and on a Russian layout,
    // Backspace and letters typed while the field shows, and a release.
    #[test]
    fn reads_the_keys_of_the_search_field() {
        let typed = |key, mods, text: &str, base| {
            search_key(&KeyEvent {
                key,
                action: KeyAction::Press,
                mods,
                consumed: Mods::default(),
                text: text.to_owned(),
                base,
            })
        };
        let none = Mods::default();
        // Escape closes the field.
        assert_eq!(typed(Key::Escape, none, "", None), Some(SearchKey::Close));
        // Enter and Ctrl+G go to the older match, and with Shift to the
        // newer one.
        let keypad = Key::Keypad(KeypadKey::Enter);
        for key in [Key::Enter, keypad] {
            assert_eq!(typed(key, none, "\r", None), Some(SearchKey::Older));
            assert_eq!(typed(key, Mods::SHIFT, "\r", None), Some(SearchKey::Newer));
        }
        let g = Key::Char('g');
        let ctrl_shift = Mods::CTRL | Mods::SHIFT;
        assert_eq!(typed(g, Mods::CTRL, "", None), Some(SearchKey::Older));
        assert_eq!(
            typed(Key::Char('G'), ctrl_shift, "", None),
            Some(SearchKey::Newer)
        );
        // On a Russian layout the key at the place of G does too.
        let ghe = Key::Char('\u{43f}');
        assert_eq!(
            typed(ghe, Mods::CTRL, "", Some('g')),
            Some(SearchKey::Older)
        );
        // Alt+C, Alt+W and Alt+R switch the options.
        let option = |letter, base| typed(Key::Char(letter), Mods::ALT, "", base);
        let toggle = |toggle| Some(SearchKey::Toggle(toggle));
        assert_eq!(option('c', None), toggle(SearchToggle::MatchCase));
        assert_eq!(option('w', None), toggle(SearchToggle::WholeWords));
        assert_eq!(option('r', None), toggle(SearchToggle::Regex));
        assert_eq!(option('\u{43a}', Some('r')), toggle(SearchToggle::Regex));
        // Backspace erases, and a letter without Ctrl or Alt types.
        assert_eq!(
            typed(Key::Backspace, none, "", None),
            Some(SearchKey::Erase)
        );
        let x = Key::Char('x');
        assert_eq!(typed(x, none, "x", None), Some(SearchKey::Type));
        assert_eq!(typed(x, Mods::SHIFT, "X", None), Some(SearchKey::Type));
        // A letter with Ctrl or another letter with Alt does nothing, and
        // neither does a release.
        assert_eq!(typed(x, Mods::CTRL, "", None), None);
        assert_eq!(typed(x, Mods::ALT, "x", None), None);
        let release = KeyEvent {
            key: Key::Escape,
            action: KeyAction::Release,
            mods: none,
            consumed: none,
            text: String::new(),
            base: None,
        };
        assert_eq!(search_key(&release), None);
    }

    // Exercises held keys that switch or move tabs.
    // Simulates Ctrl+Page Down held until it repeats, and Ctrl+Shift+T
    // held, which opens one tab only.
    #[test]
    fn repeats_switching_and_moving_tabs_only() {
        let mut bindings = Bindings::default();
        let event = |key, action, mods| KeyEvent {
            action,
            ..self::key(key, mods, None)
        };
        // The repeats of Ctrl+Page Down switch again.
        let press = event(Key::PageDown, KeyAction::Press, Mods::CTRL);
        assert_eq!(
            bindings.take(&press, || true),
            Some(Taken::Bound(Binding::NextTab))
        );
        let repeat = event(Key::PageDown, KeyAction::Repeat, Mods::CTRL);
        assert_eq!(
            bindings.take(&repeat, || true),
            Some(Taken::Bound(Binding::NextTab))
        );
        let release = event(Key::PageDown, KeyAction::Release, Mods::CTRL);
        assert_eq!(bindings.take(&release, || true), Some(Taken::Held));
        // The repeats of Ctrl+Shift+T open nothing more.
        let both = Mods::CTRL | Mods::SHIFT;
        let t = KeyEvent {
            action: KeyAction::Press,
            ..key(Key::Char('t'), both, Some('t'))
        };
        assert_eq!(
            bindings.take(&t, || true),
            Some(Taken::Bound(Binding::NewTab))
        );
        let again = KeyEvent {
            action: KeyAction::Repeat,
            ..t.clone()
        };
        assert_eq!(bindings.take(&again, || true), Some(Taken::Held));
    }

    // Exercises the repeats and the release of a key that copies or pastes,
    // which never reach the shell.
    // Simulates Ctrl+Shift+V held until it repeats and let go after Ctrl
    // and Shift, V typed alone after it, and another key typed while C is
    // held.
    #[test]
    fn keeps_the_repeats_and_the_release_of_its_keys() {
        let mut bindings = Bindings::default();
        let both = Mods::CTRL | Mods::SHIFT;
        let none = Mods::default();
        let event = |letter, action, mods| KeyEvent {
            action,
            ..key(Key::Char(letter), mods, Some(letter))
        };
        // The press pastes, and its repeat is kept.
        let press = event('v', KeyAction::Press, both);
        assert_eq!(
            bindings.take(&press, || true),
            Some(Taken::Bound(Binding::Paste))
        );
        let repeat = event('v', KeyAction::Repeat, both);
        assert_eq!(bindings.take(&repeat, || true), Some(Taken::Held));
        // Its release is kept too, with Ctrl and Shift let go before it.
        let release = event('v', KeyAction::Release, none);
        assert_eq!(bindings.take(&release, || true), Some(Taken::Held));
        // V alone goes to the shell again, its release too.
        let alone = event('v', KeyAction::Press, none);
        assert_eq!(bindings.take(&alone, || true), None);
        assert_eq!(bindings.take(&release, || true), None);
        // Another key typed while C is held goes to the shell, and the
        // release of C is still kept.
        let copy = event('c', KeyAction::Press, both);
        assert_eq!(
            bindings.take(&copy, || true),
            Some(Taken::Bound(Binding::Copy))
        );
        let other = event('y', KeyAction::Press, both);
        assert_eq!(bindings.take(&other, || true), None);
        let done = event('c', KeyAction::Release, none);
        assert_eq!(bindings.take(&done, || true), Some(Taken::Held));
    }

    fn read(text: &str) -> (KeyMap, Vec<String>) {
        let config = Config::parse(text.as_bytes());
        let map = KeyMap::read(&config.root());
        let problems = config.problems().iter().map(ToString::to_string).collect();
        (map, problems)
    }

    // Exercises the text of a key.
    // Simulates keys as users write them: modifiers in either order, a
    // letter in either case, a key without text, Super, a letter that is
    // not ASCII, and keys that do not parse: a modifier that rappel does
    // not name, one given twice, one in lowercase, a modifier key as the
    // key, a modifier after the key, and no key.
    #[test]
    fn reads_the_text_of_a_key() {
        let chord = |mods, key| Some(Chord { mods, key });
        // Modifiers in either order and a letter in either case give the
        // same key.
        let both = Mods::CTRL | Mods::SHIFT;
        assert_eq!(Chord::parse("Ctrl+Shift+T"), chord(both, Key::Char('t')));
        assert_eq!(Chord::parse("Shift+Ctrl+t"), chord(both, Key::Char('t')));
        // A key without text, with Super or alone.
        assert_eq!(Chord::parse("Super+F5"), chord(Mods::SUPER, Key::F(5)));
        assert_eq!(Chord::parse("Page_Up"), chord(Mods::default(), Key::PageUp));
        // A Cyrillic letter in uppercase gives the letter that its key
        // types.
        let es = Key::Char('\u{441}');
        assert_eq!(Chord::parse("Ctrl+Cyrillic_ES"), chord(Mods::CTRL, es));
        // The others do not parse.
        for text in [
            "Control+T",
            "Ctrl+Ctrl+T",
            "ctrl+t",
            "Ctrl+Shift_L",
            "T+Ctrl",
            "Ctrl+",
            "",
        ] {
            assert_eq!(Chord::parse(text), None, "{text}");
        }
    }

    // Exercises bindings that the file adds, changes and removes.
    // Simulates a user who binds a new key to an action that keeps its
    // default key, gives a default key another action, unbinds a default
    // key, binds Alt+0 to the tenth tab and Ctrl+Shift+S to the search:
    // the other defaults stay.
    #[test]
    fn binds_and_unbinds_keys() {
        // Read the bindings, without a problem.
        let (map, problems) = read(concat!(
            "keys {\n",
            "    bind \"Ctrl+Shift+N\" { new-tab }\n",
            "    bind \"Ctrl+Shift+W\" { rename-tab }\n",
            "    unbind \"Ctrl+Shift+C\"\n",
            "    bind \"Alt+0\" { switch-tab 10 }\n",
            "    bind \"Ctrl+Shift+S\" { search }\n",
            "}\n",
        ));
        assert_eq!(problems, Vec::<String>::new());
        let both = Mods::CTRL | Mods::SHIFT;
        let letter = |ch: char, mods| map.find(&key(Key::Char(ch), mods, Some(ch)));
        // The new key opens a tab, and the default key still does.
        assert_eq!(letter('n', both), Some(Binding::NewTab));
        assert_eq!(letter('t', both), Some(Binding::NewTab));
        // Ctrl+Shift+W renames the tab instead of closing it.
        assert_eq!(letter('w', both), Some(Binding::RenameTab));
        // Ctrl+Shift+C reaches the program, and Ctrl+Shift+V still pastes.
        assert_eq!(letter('c', both), None);
        assert_eq!(letter('v', both), Some(Binding::Paste));
        // Alt+0 switches to the tenth tab.
        assert_eq!(letter('0', Mods::ALT), Some(Binding::Tab(9)));
        // Ctrl+Shift+S opens the search field, and so does Ctrl+Shift+F.
        assert_eq!(letter('s', both), Some(Binding::Search));
        assert_eq!(letter('f', both), Some(Binding::Search));
    }

    // Exercises unbind "all", wherever it stands among the binds.
    // Simulates a user who removes every default after binding one key:
    // only that key is bound.
    #[test]
    fn unbinds_every_default() {
        // Bind a key, then unbind all, without a problem.
        let (map, problems) =
            read("keys {\n    bind \"Ctrl+Shift+T\" { new-tab }\n    unbind \"all\"\n}\n");
        assert_eq!(problems, Vec::<String>::new());
        // The key that the file binds is the only one.
        let bound = Chord::parse("Ctrl+Shift+T").unwrap();
        assert_eq!(map, KeyMap(vec![(bound, Binding::NewTab)]));
    }

    // Exercises bindings that are wrong.
    // Simulates an action that rappel lacks, a key that does not parse, a
    // bind without an action and one with two, a value that an action does
    // not take, a tab out of range, an unbind of a key without a default,
    // a key bound twice, and nodes inside an action and inside an unbind:
    // each is reported at its place, and the keys keep their defaults.
    #[test]
    fn reports_wrong_bindings() {
        // Read the bindings.
        let (map, problems) = read(concat!(
            "keys {\n",
            "    bind \"Ctrl+Shift+Q\" { quit }\n",
            "    bind \"Control+Q\" { copy }\n",
            "    bind \"Ctrl+Shift+T\"\n",
            "    bind \"Ctrl+Shift+T\" { copy; paste; }\n",
            "    bind \"Ctrl+Shift+T\" { copy 1 }\n",
            "    bind \"Alt+0\" { switch-tab 0 }\n",
            "    unbind \"Ctrl+Shift+Y\"\n",
            "    bind \"Ctrl+Shift+P\" { copy }\n",
            "    bind \"Ctrl+Shift+p\" { paste }\n",
            "    bind \"Ctrl+Shift+L\" { tab-list { tpye 1 } }\n",
            "    unbind \"Ctrl+Shift+V\" { paste }\n",
            "}\n",
        ));
        // Each mistake is reported at its place.
        assert_eq!(
            problems,
            [
                "2:27: quit is not an action",
                "3:10: bind takes a key, such as \"Ctrl+Shift+T\"",
                "4:5: bind takes one action in its block, such as { new-tab }",
                "5:5: bind takes one action in its block, such as { new-tab }",
                "6:27: copy takes no value",
                "7:31: switch-tab takes a whole number from 1 to 99",
                "8:5: Ctrl+Shift+Y has no default binding",
                "9:5: Ctrl+Shift+P is bound again at 10:5, so this binding is ignored",
                "11:38: tpye is not a setting of tab-list",
                "12:29: paste is not a setting of unbind",
            ]
        );
        // The wrong bindings bind nothing, Ctrl+Shift+T keeps its default,
        // and the later binding of Ctrl+Shift+P is kept.
        let both = Mods::CTRL | Mods::SHIFT;
        let letter = |ch: char, mods| map.find(&key(Key::Char(ch), mods, Some(ch)));
        assert_eq!(letter('q', both), None);
        assert_eq!(letter('t', both), Some(Binding::NewTab));
        assert_eq!(letter('0', Mods::ALT), None);
        assert_eq!(letter('p', both), Some(Binding::Paste));
    }

    // Exercises the keys that scroll the view, with the defaults of VTE.
    // Simulates a shell that marks two prompts with OSC 133 A and printed
    // more than a screen, and a user who goes through its output by pages,
    // by rows, to the top and the bottom, and from prompt to prompt.
    #[test]
    fn scrolls_the_view_with_the_keys_of_vte() {
        let map = KeyMap::default();
        let mut terminal = Terminal::new(10, 3);
        // Print twelve rows, with a prompt on the first and the seventh: ten
        // of them go to the scrollback.
        for line in 1..=12 {
            let prompt = if line == 1 || line == 7 { PROMPT } else { "" };
            terminal.advance(format!("{prompt}{line}\r\n").as_bytes());
        }
        let shift = Mods::SHIFT;
        let both = Mods::CTRL | Mods::SHIFT;
        let press = |key, mods, terminal: &mut Terminal| {
            let binding = map.find(&self::key(key, mods, None)).unwrap();
            (scroll(binding, terminal), terminal.view_offset())
        };
        // Shift+Page Up goes back a page of three rows, and Ctrl+Shift+Up a
        // row more.
        assert_eq!(press(Key::PageUp, shift, &mut terminal), (true, 3));
        assert_eq!(press(Key::Up, both, &mut terminal), (true, 4));
        // Ctrl+Shift+Down and Shift+Page Down go forward, down to the screen.
        assert_eq!(press(Key::Down, both, &mut terminal), (true, 3));
        assert_eq!(press(Key::PageDown, shift, &mut terminal), (true, 0));
        assert_eq!(press(Key::PageDown, shift, &mut terminal), (false, 0));
        // Shift+Home goes to the oldest row, and Shift+End back to the
        // screen.
        assert_eq!(press(Key::Home, shift, &mut terminal), (true, 10));
        assert_eq!(press(Key::End, shift, &mut terminal), (true, 0));
        // Ctrl+Shift+Left goes up to the second prompt, then the first, and
        // Ctrl+Shift+Right down to the second, and finds no third.
        assert_eq!(press(Key::Left, both, &mut terminal), (true, 4));
        assert_eq!(press(Key::Left, both, &mut terminal), (true, 10));
        assert_eq!(press(Key::Right, both, &mut terminal), (true, 4));
        assert_eq!(press(Key::Right, both, &mut terminal), (false, 4));
    }

    // Exercises a key that scrolls the view on the alternate screen.
    // Simulates Shift+Page Up held in a full-screen program, which reads
    // it, then on the normal screen, where it repeats, and Ctrl+Shift+T,
    // which needs no screen.
    #[test]
    fn leaves_the_scroll_keys_to_full_screen_programs() {
        let mut bindings = Bindings::default();
        let event = |action| KeyEvent {
            action,
            ..key(Key::PageUp, Mods::SHIFT, None)
        };
        let (press, repeat, release) = (KeyAction::Press, KeyAction::Repeat, KeyAction::Release);
        // On the alternate screen the press, its repeat and its release go
        // to the program.
        for action in [press, repeat, release] {
            assert_eq!(bindings.take(&event(action), || false), None);
        }
        // On the normal screen the press scrolls, its repeat scrolls again,
        // and its release is kept.
        let page = Some(Taken::Bound(Binding::ScrollPageUp));
        assert_eq!(bindings.take(&event(press), || true), page);
        assert_eq!(bindings.take(&event(repeat), || true), page);
        assert_eq!(bindings.take(&event(release), || true), Some(Taken::Held));
        // A key that does not scroll does not ask for the screen.
        let t = key(Key::Char('t'), Mods::CTRL | Mods::SHIFT, Some('t'));
        let opened = bindings.take(&t, || unreachable!("Ctrl+Shift+T scrolls nothing"));
        assert_eq!(opened, Some(Taken::Bound(Binding::NewTab)));
    }
}
