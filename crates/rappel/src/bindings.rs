use rappel_vt::{Key, KeyAction, KeyEvent, KeypadKey, Mods};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Copy,
    Paste,
    NewTab,
    CloseTab,
    PreviousTab,
    NextTab,
    MoveTabLeft,
    MoveTabRight,
    Tab(usize),
    TabList,
    RenameTab,
    Held,
}

impl Binding {
    fn repeats(self) -> bool {
        matches!(
            self,
            Binding::PreviousTab | Binding::NextTab | Binding::MoveTabLeft | Binding::MoveTabRight
        )
    }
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

#[derive(Default)]
pub struct Bindings {
    held: Option<(Key, Binding)>,
}

impl Bindings {
    pub fn take(&mut self, event: &KeyEvent) -> Option<Binding> {
        let held = self.held.filter(|&(key, _)| key == event.key);
        match event.action {
            KeyAction::Press => {
                let taken = binding(event);
                if let Some(binding) = taken {
                    self.held = Some((event.key, binding));
                }
                taken
            }
            KeyAction::Repeat => held.map(|(_, binding)| {
                if binding.repeats() {
                    binding
                } else {
                    Binding::Held
                }
            }),
            KeyAction::Release => held.map(|_| {
                self.held = None;
                Binding::Held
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

fn binding(event: &KeyEvent) -> Option<Binding> {
    let others = [Mods::SUPER, Mods::HYPER, Mods::META];
    if others.into_iter().any(|other| event.mods.contains(other)) {
        return None;
    }
    let ctrl = event.mods.contains(Mods::CTRL);
    let shift = event.mods.contains(Mods::SHIFT);
    let alt = event.mods.contains(Mods::ALT);
    match (ctrl, shift, alt) {
        (true, true, false) => with_ctrl_shift(event),
        (true, false, false) => match event.key {
            Key::PageUp => Some(Binding::PreviousTab),
            Key::PageDown => Some(Binding::NextTab),
            _ => None,
        },
        (false, false, true) => {
            let digit = event.base?.to_digit(10)?;
            let place = usize::try_from(digit).ok()?.checked_sub(1)?;
            Some(Binding::Tab(place))
        }
        _ => None,
    }
}

fn with_ctrl_shift(event: &KeyEvent) -> Option<Binding> {
    match event.key {
        Key::PageUp => return Some(Binding::MoveTabLeft),
        Key::PageDown => return Some(Binding::MoveTabRight),
        _ => {}
    }
    let letter = match event.key {
        Key::Char(letter) if letter.is_ascii() => letter,
        _ => event.base?,
    };
    match letter.to_ascii_lowercase() {
        'c' => Some(Binding::Copy),
        'v' => Some(Binding::Paste),
        't' => Some(Binding::NewTab),
        'w' => Some(Binding::CloseTab),
        'o' => Some(Binding::TabList),
        'r' => Some(Binding::RenameTab),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(binding(&key(Key::Char('x'), both, Some('x'))), None);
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
        assert_eq!(bindings.take(&press), Some(Binding::NextTab));
        let repeat = event(Key::PageDown, KeyAction::Repeat, Mods::CTRL);
        assert_eq!(bindings.take(&repeat), Some(Binding::NextTab));
        let release = event(Key::PageDown, KeyAction::Release, Mods::CTRL);
        assert_eq!(bindings.take(&release), Some(Binding::Held));
        // The repeats of Ctrl+Shift+T open nothing more.
        let both = Mods::CTRL | Mods::SHIFT;
        let t = KeyEvent {
            action: KeyAction::Press,
            ..key(Key::Char('t'), both, Some('t'))
        };
        assert_eq!(bindings.take(&t), Some(Binding::NewTab));
        let again = KeyEvent {
            action: KeyAction::Repeat,
            ..t.clone()
        };
        assert_eq!(bindings.take(&again), Some(Binding::Held));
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
        assert_eq!(bindings.take(&press), Some(Binding::Paste));
        let repeat = event('v', KeyAction::Repeat, both);
        assert_eq!(bindings.take(&repeat), Some(Binding::Held));
        // Its release is kept too, with Ctrl and Shift let go before it.
        let release = event('v', KeyAction::Release, none);
        assert_eq!(bindings.take(&release), Some(Binding::Held));
        // V alone goes to the shell again, its release too.
        let alone = event('v', KeyAction::Press, none);
        assert_eq!(bindings.take(&alone), None);
        assert_eq!(bindings.take(&release), None);
        // Another key typed while C is held goes to the shell, and the
        // release of C is still kept.
        let copy = event('c', KeyAction::Press, both);
        assert_eq!(bindings.take(&copy), Some(Binding::Copy));
        let other = event('x', KeyAction::Press, both);
        assert_eq!(bindings.take(&other), None);
        let done = event('c', KeyAction::Release, none);
        assert_eq!(bindings.take(&done), Some(Binding::Held));
    }
}
