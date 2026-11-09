use rappel_vt::{Key, KeyAction, KeyEvent, Mods};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Copy,
    Paste,
    Held,
}

#[derive(Default)]
pub struct Bindings {
    held: Option<Key>,
}

impl Bindings {
    pub fn take(&mut self, event: &KeyEvent) -> Option<Binding> {
        match event.action {
            KeyAction::Press => {
                let taken = binding(event);
                if taken.is_some() {
                    self.held = Some(event.key);
                }
                taken
            }
            KeyAction::Repeat if self.held == Some(event.key) => Some(Binding::Held),
            KeyAction::Release if self.held == Some(event.key) => {
                self.held = None;
                Some(Binding::Held)
            }
            KeyAction::Repeat | KeyAction::Release => None,
        }
    }
}

fn binding(event: &KeyEvent) -> Option<Binding> {
    let others = [Mods::ALT, Mods::SUPER, Mods::HYPER, Mods::META];
    if !event.mods.contains(Mods::CTRL | Mods::SHIFT)
        || others.into_iter().any(|other| event.mods.contains(other))
    {
        return None;
    }
    let letter = match event.key {
        Key::Char(letter) if letter.is_ascii() => letter,
        _ => event.base?,
    };
    match letter.to_ascii_lowercase() {
        'c' => Some(Binding::Copy),
        'v' => Some(Binding::Paste),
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
