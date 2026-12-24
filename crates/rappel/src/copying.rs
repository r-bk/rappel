use rappel_store::TabId;
use rappel_ui::{CopyLabelColors, CopyLabelView};
use rappel_vt::{CopyMove, Key, KeyAction, KeyEvent, KeypadKey, Mods, SelectionKind};

use crate::{io::Grid, tab::Tab};

pub struct Copier {
    pub label: CopyLabelView,
    open: Option<Open>,
}

struct Open {
    tab: TabId,
    pane: u32,
    grid: Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Move(CopyMove),
    Select(SelectionKind),
    SelectOutput,
    Escape,
    Copy,
    Search,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Changed,
    Closed,
    Copied(String),
    Search,
}

impl Copier {
    pub fn new(colors: CopyLabelColors) -> Copier {
        Copier {
            label: CopyLabelView::new(colors),
            open: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn holds(&self, tab: TabId, pane: u32) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.tab == tab && open.pane == pane)
    }

    pub fn open(&mut self, tab: &Tab) -> bool {
        let pane = tab.pane();
        if pane
            .io
            .update(|terminal, _| terminal.start_copy_mode())
            .is_none()
        {
            return false;
        }
        self.open = Some(Open {
            tab: tab.id,
            pane: pane.pid,
            grid: pane.grid,
        });
        true
    }

    pub fn close(&mut self, tabs: &[Tab]) -> bool {
        let Some(open) = self.open.take() else {
            return false;
        };
        let tab = tabs.iter().find(|tab| tab.id == open.tab);
        if let Some(pane) = tab.and_then(|tab| tab.panes.iter().find(|pane| pane.pid == open.pane))
        {
            pane.io.update(|terminal, _| terminal.end_copy_mode());
        }
        true
    }

    pub fn forget(&mut self) -> bool {
        self.open.take().is_some()
    }

    pub fn check(&mut self, tabs: &[Tab], active: usize) -> bool {
        let Some(open) = &self.open else {
            return false;
        };
        let pane = tabs
            .get(active)
            .filter(|tab| tab.id == open.tab)
            .map(Tab::pane);
        let kept = pane.is_some_and(|pane| pane.pid == open.pane && pane.grid == open.grid);
        !kept && self.close(tabs)
    }

    pub fn key(&mut self, event: &KeyEvent, tab: &Tab) -> Option<Outcome> {
        let open = self.open.as_ref()?;
        if !matches!(event.action, KeyAction::Press | KeyAction::Repeat) {
            return None;
        }
        let pane = tab
            .panes
            .iter()
            .find(|pane| tab.id == open.tab && pane.pid == open.pane)?;
        let outcome = match command(event)? {
            Command::Move(motion) => {
                pane.io
                    .update(|terminal, _| terminal.move_copy_cursor(motion));
                Outcome::Changed
            }
            Command::Select(kind) => {
                pane.io
                    .update(|terminal, _| terminal.toggle_copy_selection(kind));
                Outcome::Changed
            }
            Command::SelectOutput => pane
                .io
                .update(|terminal, _| terminal.select_command_output())?
                .then_some(Outcome::Changed)?,
            Command::Escape => {
                let cleared = pane.io.update(|terminal, _| {
                    let selected = terminal.has_selection();
                    terminal.clear_selection();
                    selected
                });
                if cleared == Some(true) {
                    Outcome::Changed
                } else {
                    self.close_in(pane);
                    Outcome::Closed
                }
            }
            Command::Copy => {
                let text = pane.io.update(|terminal, _| terminal.selection_text());
                self.close_in(pane);
                match text.flatten() {
                    Some(text) => Outcome::Copied(text),
                    None => Outcome::Closed,
                }
            }
            Command::Search => Outcome::Search,
        };
        Some(outcome)
    }

    fn close_in(&mut self, pane: &crate::pane::Pane) {
        self.open = None;
        pane.io.update(|terminal, _| terminal.end_copy_mode());
    }
}

fn command(event: &KeyEvent) -> Option<Command> {
    let ctrl = event.mods.contains(Mods::CTRL);
    let held = [Mods::ALT, Mods::SUPER, Mods::HYPER, Mods::META]
        .iter()
        .any(|&held| event.mods.contains(held));
    if held {
        return None;
    }
    let motion = match event.key {
        Key::Escape => return Some(Command::Escape),
        Key::Enter | Key::Keypad(KeypadKey::Enter) => return Some(Command::Copy),
        Key::Left | Key::Keypad(KeypadKey::Left) if ctrl => CopyMove::WordBack,
        Key::Right | Key::Keypad(KeypadKey::Right) if ctrl => CopyMove::WordForward,
        Key::Left | Key::Keypad(KeypadKey::Left) => CopyMove::Left,
        Key::Right | Key::Keypad(KeypadKey::Right) => CopyMove::Right,
        Key::Up | Key::Keypad(KeypadKey::Up) => CopyMove::Up,
        Key::Down | Key::Keypad(KeypadKey::Down) => CopyMove::Down,
        Key::Home | Key::Keypad(KeypadKey::Home) => CopyMove::LineStart,
        Key::End | Key::Keypad(KeypadKey::End) => CopyMove::LineEnd,
        Key::PageUp | Key::Keypad(KeypadKey::PageUp) => CopyMove::PageUp,
        Key::PageDown | Key::Keypad(KeypadKey::PageDown) => CopyMove::PageDown,
        _ if ctrl => return None,
        _ => match typed(event)? {
            'h' => CopyMove::Left,
            'j' => CopyMove::Down,
            'k' => CopyMove::Up,
            'l' => CopyMove::Right,
            'b' => CopyMove::WordBack,
            'w' => CopyMove::WordForward,
            '0' => CopyMove::LineStart,
            '$' => CopyMove::LineEnd,
            'g' => CopyMove::Top,
            'G' => CopyMove::Bottom,
            '[' => CopyMove::PreviousPrompt,
            ']' => CopyMove::NextPrompt,
            'v' => return Some(Command::Select(SelectionKind::Cells)),
            'V' => return Some(Command::Select(SelectionKind::Lines)),
            'o' => return Some(Command::SelectOutput),
            'y' => return Some(Command::Copy),
            '/' => return Some(Command::Search),
            _ => return None,
        },
    };
    Some(Command::Move(motion))
}

fn typed(event: &KeyEvent) -> Option<char> {
    let mut chars = event.text.chars();
    if let (Some(typed), None) = (chars.next(), chars.next())
        && typed.is_ascii_graphic()
    {
        return Some(typed);
    }
    let base = event.base?;
    Some(match (base, event.mods.contains(Mods::SHIFT)) {
        ('4', true) => '$',
        (base, true) => base.to_ascii_uppercase(),
        (base, false) => base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, mods: Mods, text: &str, base: Option<char>) -> KeyEvent {
        KeyEvent {
            key,
            action: KeyAction::Press,
            mods,
            consumed: Mods::default(),
            text: text.to_owned(),
            base,
        }
    }

    // Exercises the keys of copy mode: the letters by the character they
    // type, the arrows with and without Ctrl, and the keys that it leaves
    // alone.
    // Simulates presses on the US layout, then on the Russian one, whose
    // letters are not ASCII, so that the base key decides.
    #[test]
    fn reads_the_keys_of_copy_mode() {
        let none = Mods::default();
        // Letters and signs by what they type, Shift included.
        let typed =
            |c: char, text: &str, mods: Mods| command(&key(Key::Char(c), mods, text, Some(c)));
        assert_eq!(typed('j', "j", none), Some(Command::Move(CopyMove::Down)));
        assert_eq!(
            typed('g', "G", Mods::SHIFT),
            Some(Command::Move(CopyMove::Bottom))
        );
        assert_eq!(
            typed('4', "$", Mods::SHIFT),
            Some(Command::Move(CopyMove::LineEnd))
        );
        assert_eq!(
            typed('v', "V", Mods::SHIFT),
            Some(Command::Select(SelectionKind::Lines))
        );
        assert_eq!(typed('/', "/", none), Some(Command::Search));
        // A letter with Ctrl or Alt does nothing.
        assert_eq!(typed('j', "j", Mods::CTRL), None);
        assert_eq!(typed('j', "j", Mods::ALT), None);
        // The arrows move by cell, and by word with Ctrl.
        let arrow = |k: Key, mods: Mods| command(&key(k, mods, "", None));
        assert_eq!(arrow(Key::Left, none), Some(Command::Move(CopyMove::Left)));
        assert_eq!(
            arrow(Key::Left, Mods::CTRL),
            Some(Command::Move(CopyMove::WordBack))
        );
        assert_eq!(arrow(Key::Enter, none), Some(Command::Copy));
        assert_eq!(arrow(Key::Escape, none), Some(Command::Escape));
        assert_eq!(arrow(Key::Tab, none), None);
        // On the Russian layout the base key decides, Shift included.
        let russian = |c: char, base: char, mods: Mods| {
            let text = c.to_string();
            command(&key(Key::Char(c), mods, &text, Some(base)))
        };
        assert_eq!(
            russian('\u{43e}', 'j', none),
            Some(Command::Move(CopyMove::Down))
        );
        assert_eq!(
            russian('\u{41f}', 'g', Mods::SHIFT),
            Some(Command::Move(CopyMove::Bottom))
        );
    }
}
