use std::{env, ffi::OsString, fs::File, os::unix::fs::FileExt, time::Duration};

use rappel_vt::{Key, KeyAction, KeyEvent, KeypadKey, MediaKey, ModifierKey, Mods};
use smithay_client_toolkit::reexports::calloop::{
    LoopHandle, RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use xkbcommon::xkb::{
    self, Keycode, Keysym,
    compose::{self, FeedResult, Status},
    keysyms,
};

const EVDEV_OFFSET: u32 = 8;
const REAL_MODS: [&str; 8] = [
    "Shift", "Lock", "Control", "Mod1", "Mod2", "Mod3", "Mod4", "Mod5",
];
const KITTY_MODS: [(Mods, &[&str]); 8] = [
    (Mods::SHIFT, &["Shift"]),
    (Mods::ALT, &["Alt", "Mod1"]),
    (Mods::CTRL, &["Control"]),
    (Mods::SUPER, &["Super", "Mod4"]),
    (Mods::HYPER, &["Hyper"]),
    (Mods::META, &["Meta"]),
    (Mods::CAPS_LOCK, &["Lock"]),
    (Mods::NUM_LOCK, &["NumLock", "Mod2"]),
];

pub(crate) struct Keys {
    context: xkb::Context,
    compose: Option<compose::State>,
    layout: Option<Layout>,
    held: Vec<Held>,
    repeat: Option<(Duration, Duration)>,
}

pub(crate) struct Repeat<S: 'static> {
    handle: LoopHandle<'static, S>,
    running: Option<(u32, RegistrationToken)>,
}

struct Layout {
    keymap: xkb::Keymap,
    state: xkb::State,
    mods: [Modifier; 8],
}

#[derive(Clone, Copy, Default)]
struct Modifier {
    mods: Mods,
    mapped: xkb::ModMask,
    own: xkb::ModMask,
}

struct Held {
    code: u32,
    event: Option<KeyEvent>,
}

impl Keys {
    pub(crate) fn new() -> Keys {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let locale = locale();
        let table =
            compose::Table::new_from_locale(&context, &locale, compose::COMPILE_NO_FLAGS).ok();
        if table.is_none() {
            tracing::info!(
                locale = %locale.to_string_lossy(),
                "rappel finds no compose table for the locale, so dead keys do not compose"
            );
        }
        Keys::with_compose(context, table)
    }

    fn with_compose(context: xkb::Context, table: Option<compose::Table>) -> Keys {
        Keys {
            compose: table.map(|table| compose::State::new(&table, compose::STATE_NO_FLAGS)),
            context,
            layout: None,
            held: Vec::new(),
            repeat: None,
        }
    }

    pub(crate) fn read_keymap(&mut self, file: File, size: u32) {
        match keymap_text(&file, size) {
            Some(text) => {
                match xkb::Keymap::new_from_string(
                    &self.context,
                    text,
                    xkb::KEYMAP_FORMAT_TEXT_V1,
                    xkb::KEYMAP_COMPILE_NO_FLAGS,
                ) {
                    Some(keymap) => self.set_keymap(keymap),
                    None => {
                        tracing::warn!("rappel cannot compile the keymap of the compositor");
                        self.layout = None;
                    }
                }
            }
            None => self.layout = None,
        }
        self.leave();
    }

    fn set_keymap(&mut self, keymap: xkb::Keymap) {
        self.layout = Some(Layout {
            mods: modifiers(&keymap),
            state: xkb::State::new(&keymap),
            keymap,
        });
    }

    pub(crate) fn set_modifiers(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        if let Some(layout) = &mut self.layout {
            layout
                .state
                .update_mask(depressed, latched, locked, 0, 0, group);
        }
    }

    pub(crate) fn set_repeat(&mut self, rate: i32, delay: i32) {
        self.repeat = u32::try_from(rate)
            .ok()
            .filter(|&rate| rate > 0)
            .map(|rate| {
                let delay = Duration::from_millis(u64::try_from(delay).unwrap_or(0));
                (delay, Duration::from_secs(1) / rate)
            });
    }

    pub(crate) fn repeat_info(&self) -> Option<(Duration, Duration)> {
        self.repeat
    }

    pub(crate) fn repeat_after(&self, code: u32) -> Option<(Duration, Duration)> {
        self.layout
            .as_ref()?
            .keymap
            .key_repeats(keycode(code)?)
            .then_some(self.repeat)
            .flatten()
    }

    pub(crate) fn leave(&mut self) {
        if let Some(compose) = &mut self.compose {
            compose.reset();
        }
        self.held.clear();
        if let Some(layout) = &mut self.layout {
            let locked = layout.state.serialize_mods(xkb::STATE_MODS_LOCKED);
            let group = layout.state.serialize_layout(xkb::STATE_LAYOUT_LOCKED);
            layout.state.update_mask(0, 0, locked, 0, 0, group);
        }
    }

    pub(crate) fn mods(&self) -> Mods {
        self.layout.as_ref().map_or_else(Mods::default, |layout| {
            layout.mods_of(layout.state.serialize_mods(xkb::STATE_MODS_EFFECTIVE))
        })
    }

    pub(crate) fn press(&mut self, code: u32) -> Option<KeyEvent> {
        let layout = self.layout.as_ref()?;
        let keycode = keycode(code)?;
        let mut text = None;
        let mut swallowed = false;
        if let Some(compose) = &mut self.compose
            && compose.feed(layout.state.key_get_one_sym(keycode)) == FeedResult::Accepted
        {
            match compose.status() {
                Status::Composing => swallowed = true,
                Status::Composed => {
                    text = Some(printable(&compose.utf8().unwrap_or_default()));
                    compose.reset();
                }
                Status::Cancelled => {
                    compose.reset();
                    swallowed = true;
                }
                Status::Nothing => {}
            }
        }
        let event = if swallowed {
            None
        } else {
            self.key(code)
                .and_then(|key| self.event(code, key, KeyAction::Press, text))
        };
        self.held.retain(|held| held.code != code);
        self.held.push(Held {
            code,
            event: event.clone(),
        });
        event
    }

    pub(crate) fn repeat(&self, code: u32) -> Option<KeyEvent> {
        let press = self
            .held
            .iter()
            .find(|held| held.code == code)?
            .event
            .as_ref()?;
        self.event(code, press.key, KeyAction::Repeat, None)
    }

    pub(crate) fn release(&mut self, code: u32) -> Option<KeyEvent> {
        let index = self.held.iter().position(|held| held.code == code)?;
        let press = self.held.remove(index).event?;
        self.event(code, press.key, KeyAction::Release, None)
    }

    fn key(&self, code: u32) -> Option<Key> {
        let layout = self.layout.as_ref()?;
        let keycode = keycode(code)?;
        let sym = layout.state.key_get_one_sym(keycode);
        let group = layout.state.key_get_layout(keycode);
        let unshifted = layout
            .keymap
            .key_get_syms_by_level(keycode, group, 0)
            .first()
            .copied();
        key(sym, unshifted)
    }

    fn event(
        &self,
        code: u32,
        key: Key,
        action: KeyAction,
        text: Option<String>,
    ) -> Option<KeyEvent> {
        let layout = self.layout.as_ref()?;
        let keycode = keycode(code)?;
        let own = match key {
            Key::Modifier(modifier) => layout.own(modifier),
            _ => Mods::default(),
        };
        let effective = layout.state.serialize_mods(xkb::STATE_MODS_EFFECTIVE);
        let mods = layout.mods.iter().fold(Mods::default(), |mods, m| {
            let active = if own.contains(m.mods) {
                action != KeyAction::Release || self.holds_other(code, m.mods)
            } else {
                m.own & effective != 0
            };
            if active { mods | m.mods } else { mods }
        });
        Some(KeyEvent {
            key,
            action,
            mods,
            consumed: layout.mods_of(layout.state.key_get_consumed_mods(keycode)),
            text: text.unwrap_or_else(|| text_of(&layout.state, keycode)),
            base: base(code),
        })
    }

    fn holds_other(&self, code: u32, mods: Mods) -> bool {
        self.held.iter().any(|held| {
            held.code != code
                && held
                    .event
                    .as_ref()
                    .and_then(|event| match event.key {
                        Key::Modifier(modifier) => self.layout.as_ref().map(|l| l.own(modifier)),
                        _ => None,
                    })
                    .is_some_and(|own| own.contains(mods))
        })
    }
}

impl<S: 'static> Repeat<S> {
    pub(crate) fn new(handle: LoopHandle<'static, S>) -> Repeat<S> {
        Repeat {
            handle,
            running: None,
        }
    }

    pub(crate) fn press(
        &mut self,
        keys: &mut Keys,
        code: u32,
        tick: impl FnMut(&mut S) -> bool + 'static,
    ) -> Option<KeyEvent> {
        let event = keys.press(code);
        if let Some(every) = keys.repeat_after(code) {
            self.start(code, every, tick);
        }
        event
    }

    pub(crate) fn release(&mut self, keys: &mut Keys, code: u32) -> Option<KeyEvent> {
        self.stop_key(code);
        keys.release(code)
    }

    fn start(
        &mut self,
        code: u32,
        (delay, interval): (Duration, Duration),
        mut tick: impl FnMut(&mut S) -> bool + 'static,
    ) {
        self.stop();
        let timer = Timer::from_duration(delay);
        match self.handle.insert_source(timer, move |_, _, state| {
            if tick(state) {
                TimeoutAction::ToDuration(interval)
            } else {
                TimeoutAction::Drop
            }
        }) {
            Ok(token) => self.running = Some((code, token)),
            Err(error) => tracing::warn!(%error, "rappel cannot repeat the key"),
        }
    }

    fn stop_key(&mut self, code: u32) {
        if self.running.is_some_and(|(running, _)| running == code) {
            self.stop();
        }
    }

    pub(crate) fn stop(&mut self) {
        if let Some((_, token)) = self.running.take() {
            self.handle.remove(token);
        }
    }
}

impl Layout {
    fn mods_of(&self, mask: xkb::ModMask) -> Mods {
        self.mods
            .iter()
            .filter(|m| m.own & mask != 0)
            .fold(Mods::default(), |mods, m| mods | m.mods)
    }

    fn own(&self, modifier: ModifierKey) -> Mods {
        let nominal = match modifier {
            ModifierKey::LeftShift | ModifierKey::RightShift => Mods::SHIFT,
            ModifierKey::LeftControl | ModifierKey::RightControl => Mods::CTRL,
            ModifierKey::LeftAlt | ModifierKey::RightAlt => Mods::ALT,
            ModifierKey::LeftSuper | ModifierKey::RightSuper => Mods::SUPER,
            ModifierKey::LeftHyper | ModifierKey::RightHyper => Mods::HYPER,
            ModifierKey::LeftMeta | ModifierKey::RightMeta => Mods::META,
            ModifierKey::IsoLevel3Shift | ModifierKey::IsoLevel5Shift => return Mods::default(),
        };
        let mapped = self
            .mods
            .iter()
            .find(|m| m.mods == nominal)
            .map_or(0, |m| m.mapped);
        self.mods_of(mapped)
    }
}

fn locale() -> OsString {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .filter_map(env::var_os)
        .find(|value| !value.is_empty())
        .unwrap_or_else(|| "C".into())
}

fn keymap_text(file: &File, size: u32) -> Option<String> {
    let mut bytes = vec![0; size as usize];
    file.read_exact_at(&mut bytes, 0)
        .inspect_err(|error| tracing::warn!(%error, "rappel cannot read the keymap file"))
        .ok()?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes.truncate(end);
    String::from_utf8(bytes)
        .inspect_err(|_| tracing::warn!("the keymap of the compositor is not UTF-8"))
        .ok()
}

fn modifiers(keymap: &xkb::Keymap) -> [Modifier; 8] {
    let real: Vec<u32> = REAL_MODS
        .iter()
        .map(|name| keymap.mod_get_index(*name))
        .filter(|&index| index < u32::BITS)
        .collect();
    let all = real.iter().fold(0, |mask, &bit| mask | 1 << bit);
    let mut probe = xkb::State::new(keymap);
    let mut active = |index: u32, mask: xkb::ModMask| {
        probe.update_mask(mask, 0, 0, 0, 0, 0);
        probe.mod_index_is_active(index, xkb::STATE_MODS_EFFECTIVE)
    };
    let mut mapping = |name: &str| {
        let index = keymap.mod_get_index(name);
        if index == xkb::MOD_INVALID || !active(index, all) {
            return 0;
        }
        real.iter()
            .filter(|&&bit| !active(index, all & !(1 << bit)))
            .fold(0, |mask, &bit| mask | 1 << bit)
    };
    let mut taken = 0;
    let mut mods = [Modifier::default(); 8];
    for (slot, (kitty, names)) in mods.iter_mut().zip(KITTY_MODS) {
        let mapped = names
            .iter()
            .map(|name| mapping(name))
            .find(|&mask| mask != 0)
            .unwrap_or(0);
        let own = mapped & !taken;
        taken |= own;
        *slot = Modifier {
            mods: kitty,
            mapped,
            own,
        };
    }
    mods
}

fn keycode(code: u32) -> Option<Keycode> {
    code.checked_add(EVDEV_OFFSET).map(Keycode::new)
}

fn text_of(state: &xkb::State, keycode: Keycode) -> String {
    let syms = state.key_get_syms(keycode);
    let text: String = if syms.len() == 1 {
        char_of(state.key_get_one_sym(keycode))
            .into_iter()
            .collect()
    } else {
        syms.iter().filter_map(|&sym| char_of(sym)).collect()
    };
    printable(&text)
}

fn printable(text: &str) -> String {
    if text.chars().any(char::is_control) {
        String::new()
    } else {
        text.to_owned()
    }
}

fn char_of(sym: Keysym) -> Option<char> {
    char::from_u32(xkb::keysym_to_utf32(sym)).filter(|&c| c != '\0')
}

pub fn key_named(name: &str) -> Option<Key> {
    if name.contains('\0') {
        return None;
    }
    key(xkb::keysym_from_name(name, xkb::KEYSYM_NO_FLAGS), None)
}

fn key(sym: Keysym, unshifted: Option<Keysym>) -> Option<Key> {
    keypad(sym.raw())
        .or_else(|| unshifted.and_then(|sym| function(sym.raw())))
        .or_else(|| function(sym.raw()))
        .or_else(|| {
            unshifted
                .and_then(char_of)
                .filter(|c| !c.is_control())
                .or_else(|| char_of(sym).filter(|c| !c.is_control()))
                .map(Key::Char)
        })
}

fn keypad(sym: u32) -> Option<Key> {
    Some(Key::Keypad(match sym {
        keysyms::KEY_KP_0 => KeypadKey::Zero,
        keysyms::KEY_KP_1 => KeypadKey::One,
        keysyms::KEY_KP_2 => KeypadKey::Two,
        keysyms::KEY_KP_3 => KeypadKey::Three,
        keysyms::KEY_KP_4 => KeypadKey::Four,
        keysyms::KEY_KP_5 => KeypadKey::Five,
        keysyms::KEY_KP_6 => KeypadKey::Six,
        keysyms::KEY_KP_7 => KeypadKey::Seven,
        keysyms::KEY_KP_8 => KeypadKey::Eight,
        keysyms::KEY_KP_9 => KeypadKey::Nine,
        keysyms::KEY_KP_Decimal => KeypadKey::Decimal,
        keysyms::KEY_KP_Divide => KeypadKey::Divide,
        keysyms::KEY_KP_Multiply => KeypadKey::Multiply,
        keysyms::KEY_KP_Subtract => KeypadKey::Subtract,
        keysyms::KEY_KP_Add => KeypadKey::Add,
        keysyms::KEY_KP_Enter => KeypadKey::Enter,
        keysyms::KEY_KP_Equal => KeypadKey::Equal,
        keysyms::KEY_KP_Separator => KeypadKey::Separator,
        keysyms::KEY_KP_Left => KeypadKey::Left,
        keysyms::KEY_KP_Right => KeypadKey::Right,
        keysyms::KEY_KP_Up => KeypadKey::Up,
        keysyms::KEY_KP_Down => KeypadKey::Down,
        keysyms::KEY_KP_Page_Up => KeypadKey::PageUp,
        keysyms::KEY_KP_Page_Down => KeypadKey::PageDown,
        keysyms::KEY_KP_Home => KeypadKey::Home,
        keysyms::KEY_KP_End => KeypadKey::End,
        keysyms::KEY_KP_Insert => KeypadKey::Insert,
        keysyms::KEY_KP_Delete => KeypadKey::Delete,
        keysyms::KEY_KP_Begin => KeypadKey::Begin,
        _ => return None,
    }))
}

fn function(sym: u32) -> Option<Key> {
    Some(match sym {
        keysyms::KEY_Escape => Key::Escape,
        keysyms::KEY_Return => Key::Enter,
        keysyms::KEY_Tab | keysyms::KEY_ISO_Left_Tab => Key::Tab,
        keysyms::KEY_BackSpace => Key::Backspace,
        keysyms::KEY_Insert => Key::Insert,
        keysyms::KEY_Delete => Key::Delete,
        keysyms::KEY_Left => Key::Left,
        keysyms::KEY_Right => Key::Right,
        keysyms::KEY_Up => Key::Up,
        keysyms::KEY_Down => Key::Down,
        keysyms::KEY_Page_Up => Key::PageUp,
        keysyms::KEY_Page_Down => Key::PageDown,
        keysyms::KEY_Home => Key::Home,
        keysyms::KEY_End => Key::End,
        keysyms::KEY_Menu => Key::Menu,
        keysyms::KEY_Caps_Lock => Key::CapsLock,
        keysyms::KEY_Scroll_Lock => Key::ScrollLock,
        keysyms::KEY_Num_Lock => Key::NumLock,
        keysyms::KEY_Print => Key::PrintScreen,
        keysyms::KEY_Pause => Key::Pause,
        keysyms::KEY_F1..=keysyms::KEY_F35 => Key::F(u8::try_from(sym - keysyms::KEY_F1 + 1).ok()?),
        keysyms::KEY_XF86AudioPlay => Key::Media(MediaKey::Play),
        keysyms::KEY_XF86AudioPause => Key::Media(MediaKey::Pause),
        keysyms::KEY_XF86AudioStop => Key::Media(MediaKey::Stop),
        keysyms::KEY_XF86AudioForward => Key::Media(MediaKey::FastForward),
        keysyms::KEY_XF86AudioRewind => Key::Media(MediaKey::Rewind),
        keysyms::KEY_XF86AudioNext => Key::Media(MediaKey::TrackNext),
        keysyms::KEY_XF86AudioPrev => Key::Media(MediaKey::TrackPrevious),
        keysyms::KEY_XF86AudioRecord => Key::Media(MediaKey::Record),
        keysyms::KEY_XF86AudioLowerVolume => Key::Media(MediaKey::LowerVolume),
        keysyms::KEY_XF86AudioRaiseVolume => Key::Media(MediaKey::RaiseVolume),
        keysyms::KEY_XF86AudioMute => Key::Media(MediaKey::MuteVolume),
        keysyms::KEY_Shift_L => Key::Modifier(ModifierKey::LeftShift),
        keysyms::KEY_Control_L => Key::Modifier(ModifierKey::LeftControl),
        keysyms::KEY_Alt_L => Key::Modifier(ModifierKey::LeftAlt),
        keysyms::KEY_Super_L => Key::Modifier(ModifierKey::LeftSuper),
        keysyms::KEY_Hyper_L => Key::Modifier(ModifierKey::LeftHyper),
        keysyms::KEY_Meta_L => Key::Modifier(ModifierKey::LeftMeta),
        keysyms::KEY_Shift_R => Key::Modifier(ModifierKey::RightShift),
        keysyms::KEY_Control_R => Key::Modifier(ModifierKey::RightControl),
        keysyms::KEY_Alt_R => Key::Modifier(ModifierKey::RightAlt),
        keysyms::KEY_Super_R => Key::Modifier(ModifierKey::RightSuper),
        keysyms::KEY_Hyper_R => Key::Modifier(ModifierKey::RightHyper),
        keysyms::KEY_Meta_R => Key::Modifier(ModifierKey::RightMeta),
        keysyms::KEY_ISO_Level3_Shift => Key::Modifier(ModifierKey::IsoLevel3Shift),
        keysyms::KEY_ISO_Level5_Shift => Key::Modifier(ModifierKey::IsoLevel5Shift),
        _ => return None,
    })
}

fn base(code: u32) -> Option<char> {
    let (row, first) = match code {
        2..=13 => ("1234567890-=", 2),
        16..=27 => ("qwertyuiop[]", 16),
        30..=41 => ("asdfghjkl;'`", 30),
        43..=53 => ("\\zxcvbnm,./", 43),
        57 => (" ", 57),
        _ => return None,
    };
    row.chars().nth(usize::try_from(code - first).ok()?)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Seek, SeekFrom, Write},
        time::Instant,
    };

    use smithay_client_toolkit::reexports::calloop::EventLoop;

    use super::*;

    const KEY_1: u32 = 2;
    const KEY_EQUAL: u32 = 13;
    const KEY_TAB: u32 = 15;
    const KEY_Q: u32 = 16;
    const KEY_E: u32 = 18;
    const KEY_Y: u32 = 21;
    const KEY_ENTER: u32 = 28;
    const KEY_LEFTCTRL: u32 = 29;
    const KEY_A: u32 = 30;
    const KEY_LEFTSHIFT: u32 = 42;
    const KEY_C: u32 = 46;
    const KEY_RIGHTSHIFT: u32 = 54;
    const KEY_LEFTALT: u32 = 56;
    const KEY_CAPSLOCK: u32 = 58;
    const KEY_F1: u32 = 59;
    const KEY_NUMLOCK: u32 = 69;
    const KEY_KP1: u32 = 79;
    const KEY_RIGHTALT: u32 = 100;
    const KEY_LEFTMETA: u32 = 125;
    const KEY_PLAYPAUSE: u32 = 164;
    const COMPOSE: &str = "<dead_acute> <e> : \"\u{e9}\" eacute\n";

    struct Compositor {
        keys: Keys,
        state: xkb::State,
    }

    impl Compositor {
        fn new(layout: &str, variant: &str) -> Compositor {
            let context = xkb::Context::new(xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
            let table = compose::Table::new_from_buffer(
                &context,
                COMPOSE,
                "C",
                compose::FORMAT_TEXT_V1,
                compose::COMPILE_NO_FLAGS,
            )
            .unwrap();
            let keymap = names(&context, layout, variant);
            let mut keys = Keys::with_compose(context, Some(table));
            let state = xkb::State::new(&keymap);
            keys.set_keymap(keymap);
            Compositor { keys, state }
        }

        fn with_keymap(text: &str) -> Compositor {
            let context = xkb::Context::new(xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
            let keymap = xkb::Keymap::new_from_string(
                &context,
                text.to_owned(),
                xkb::KEYMAP_FORMAT_TEXT_V1,
                xkb::KEYMAP_COMPILE_NO_FLAGS,
            )
            .unwrap();
            let mut keys = Keys::with_compose(context, None);
            let state = xkb::State::new(&keymap);
            keys.set_keymap(keymap);
            Compositor { keys, state }
        }

        fn sync(&mut self) {
            self.keys.set_modifiers(
                self.state.serialize_mods(xkb::STATE_MODS_DEPRESSED),
                self.state.serialize_mods(xkb::STATE_MODS_LATCHED),
                self.state.serialize_mods(xkb::STATE_MODS_LOCKED),
                self.state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE),
            );
        }

        fn press(&mut self, code: u32) -> Option<KeyEvent> {
            self.sync();
            let event = self.keys.press(code);
            self.state
                .update_key(Keycode::new(code + EVDEV_OFFSET), xkb::KeyDirection::Down);
            self.sync();
            event
        }

        fn release(&mut self, code: u32) -> Option<KeyEvent> {
            self.sync();
            let event = self.keys.release(code);
            self.state
                .update_key(Keycode::new(code + EVDEV_OFFSET), xkb::KeyDirection::Up);
            self.sync();
            event
        }

        fn tap(&mut self, code: u32) -> Option<KeyEvent> {
            let event = self.press(code);
            self.release(code);
            event
        }
    }

    fn names(context: &xkb::Context, layout: &str, variant: &str) -> xkb::Keymap {
        xkb::Keymap::new_from_names(
            context,
            "evdev",
            "pc105",
            layout,
            variant,
            Some(String::new()),
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .unwrap()
    }

    fn press(key: Key, mods: Mods, consumed: Mods, text: &str, base: Option<char>) -> KeyEvent {
        KeyEvent {
            key,
            action: KeyAction::Press,
            mods,
            consumed,
            text: text.to_owned(),
            base,
        }
    }

    fn letter() -> Mods {
        Mods::SHIFT | Mods::CAPS_LOCK
    }

    // Exercises the event of a key that gives text.
    // Simulates typing a with nothing held, then with Shift, Caps Lock
    // and Ctrl.
    #[test]
    fn gives_the_key_without_shift_and_its_text() {
        let mut compositor = Compositor::new("us", "");
        let none = Mods::default();
        // A key alone gives its character, which is also its key, and its
        // place on the PC-101 layout. xkbcommon counts every modifier of
        // the type of the key as consumed.
        let a = press(Key::Char('a'), none, letter(), "a", Some('a'));
        assert_eq!(compositor.tap(KEY_A), Some(a.clone()));
        // Shift changes the text, not the key.
        compositor.press(KEY_LEFTSHIFT);
        let shifted = press(Key::Char('a'), Mods::SHIFT, letter(), "A", Some('a'));
        assert_eq!(compositor.tap(KEY_A), Some(shifted));
        compositor.release(KEY_LEFTSHIFT);
        // Caps Lock changes the text too, and counts as a modifier.
        compositor.tap(KEY_CAPSLOCK);
        let locked = press(Key::Char('a'), Mods::CAPS_LOCK, letter(), "A", Some('a'));
        assert_eq!(compositor.tap(KEY_A), Some(locked));
        compositor.tap(KEY_CAPSLOCK);
        // Ctrl leaves the text without the control character it makes.
        compositor.press(KEY_LEFTCTRL);
        let c = press(Key::Char('c'), Mods::CTRL, letter(), "c", Some('c'));
        assert_eq!(compositor.tap(KEY_C), Some(c));
        // Ctrl and Shift give the shifted character of a digit.
        compositor.press(KEY_LEFTSHIFT);
        let bang = press(
            Key::Char('1'),
            Mods::CTRL | Mods::SHIFT,
            Mods::SHIFT,
            "!",
            Some('1'),
        );
        assert_eq!(compositor.tap(KEY_1), Some(bang));
    }

    // Exercises the events of keys that give no text.
    // Simulates Enter, Tab with and without Shift, F1, a media key, and
    // the 1 of the keypad with Num Lock off and on.
    #[test]
    fn gives_keys_without_text() {
        let mut compositor = Compositor::new("us", "");
        let none = Mods::default();
        // Enter and Tab give no text: their control characters are left out.
        let enter = compositor.tap(KEY_ENTER).unwrap();
        assert_eq!((enter.key, enter.text.as_str()), (Key::Enter, ""));
        let tab = compositor.tap(KEY_TAB).unwrap();
        assert_eq!((tab.key, tab.mods), (Key::Tab, none));
        // Shift turns Tab into ISO_Left_Tab, which is still Tab.
        compositor.press(KEY_LEFTSHIFT);
        let back = compositor.tap(KEY_TAB).unwrap();
        assert_eq!(
            (back.key, back.mods, back.text.as_str()),
            (Key::Tab, Mods::SHIFT, "")
        );
        compositor.release(KEY_LEFTSHIFT);
        // Function and media keys have their own keys.
        assert_eq!(compositor.tap(KEY_F1).unwrap().key, Key::F(1));
        let play = compositor.tap(KEY_PLAYPAUSE).unwrap();
        assert_eq!(play.key, Key::Media(MediaKey::Play));
        // Num Lock decides what a key of the keypad is.
        let end = compositor.tap(KEY_KP1).unwrap();
        assert_eq!(
            (end.key, end.text.as_str()),
            (Key::Keypad(KeypadKey::End), "")
        );
        compositor.tap(KEY_NUMLOCK);
        let one = compositor.tap(KEY_KP1).unwrap();
        assert_eq!(
            (one.key, one.mods, one.text.as_str()),
            (Key::Keypad(KeypadKey::One), Mods::NUM_LOCK, "1")
        );
    }

    // Exercises the events of modifier keys.
    // Simulates both Shift keys pressed and released one after the other,
    // Alt pressed with Shift, and Super, on the modifiers of the pc
    // symbols, which map Meta to the real modifier of Alt.
    #[test]
    fn sets_the_modifier_of_a_modifier_key_while_it_is_held() {
        let mut compositor = Compositor::new("us", "");
        let none = Mods::default();
        let modifier = |key, mods| press(Key::Modifier(key), mods, none, "", None);
        // A modifier key comes with its own modifier, though the compositor
        // sets it only after the key.
        let left = modifier(ModifierKey::LeftShift, Mods::SHIFT);
        assert_eq!(compositor.press(KEY_LEFTSHIFT), Some(left));
        let right = modifier(ModifierKey::RightShift, Mods::SHIFT);
        assert_eq!(compositor.press(KEY_RIGHTSHIFT), Some(right));
        // Its release keeps the modifier while the other Shift is held.
        let release = compositor.release(KEY_LEFTSHIFT).unwrap();
        assert_eq!(
            (release.action, release.mods),
            (KeyAction::Release, Mods::SHIFT)
        );
        let release = compositor.release(KEY_RIGHTSHIFT).unwrap();
        assert_eq!(release.mods, none);
        // Alt stays Alt with Shift held, and Meta, which shares the real
        // modifier of Alt, is not reported.
        compositor.press(KEY_LEFTSHIFT);
        let alt = modifier(ModifierKey::LeftAlt, Mods::SHIFT | Mods::ALT);
        assert_eq!(compositor.press(KEY_LEFTALT), Some(alt));
        let a = compositor.tap(KEY_A).unwrap();
        assert_eq!(a.mods, Mods::SHIFT | Mods::ALT);
        compositor.release(KEY_LEFTALT);
        compositor.release(KEY_LEFTSHIFT);
        // Super comes alone, without Hyper.
        let meta = modifier(ModifierKey::LeftSuper, Mods::SUPER);
        assert_eq!(compositor.press(KEY_LEFTMETA), Some(meta));
        assert_eq!(compositor.tap(KEY_A).unwrap().mods, Mods::SUPER);
    }

    // Exercises Hyper on a real modifier of its own.
    // Simulates a keymap that puts Hyper_L on the left Super key and on
    // Mod3, which no other modifier uses.
    #[test]
    fn reports_hyper_on_a_real_modifier_of_its_own() {
        let mut compositor = Compositor::with_keymap(
            "xkb_keymap {
                xkb_keycodes { include \"evdev\" };
                xkb_types { include \"complete\" };
                xkb_compat { include \"complete\" };
                xkb_symbols {
                    include \"pc+us+inet(evdev)\"
                    key <LWIN> { [ Hyper_L ] };
                    modifier_map Mod3 { <LWIN> };
                };
            };",
        );
        // The key is Hyper, with Hyper among its modifiers.
        let hyper = compositor.press(KEY_LEFTMETA).unwrap();
        assert_eq!(
            (hyper.key, hyper.mods),
            (Key::Modifier(ModifierKey::LeftHyper), Mods::HYPER)
        );
        // A key typed with it has Hyper alone.
        assert_eq!(compositor.tap(KEY_A).unwrap().mods, Mods::HYPER);
    }

    // Exercises the key and the base layout key on other layouts.
    // Simulates the Y key of a German layout, which gives z, the C key of
    // a Russian one, which gives es, and AltGr with the Q key in German.
    #[test]
    fn keeps_the_place_of_the_key_on_the_pc_101_layout() {
        let mut german = Compositor::new("de", "");
        let z = german.tap(KEY_Y).unwrap();
        assert_eq!(
            (z.key, z.text.as_str(), z.base),
            (Key::Char('z'), "z", Some('y'))
        );
        // AltGr is no modifier of the protocol, and the key stays q.
        let altgr = german.press(KEY_RIGHTALT).unwrap();
        assert_eq!(
            (altgr.key, altgr.mods),
            (Key::Modifier(ModifierKey::IsoLevel3Shift), Mods::default())
        );
        let at = german.tap(KEY_Q).unwrap();
        assert_eq!(
            (at.key, at.text.as_str(), at.mods),
            (Key::Char('q'), "@", Mods::default())
        );
        let mut russian = Compositor::new("ru", "");
        let es = russian.tap(KEY_C).unwrap();
        assert_eq!(
            (es.key, es.text.as_str(), es.base),
            (Key::Char('\u{441}'), "\u{441}", Some('c'))
        );
    }

    // Exercises the active layout.
    // Simulates a keymap with a US and a Russian layout, and the
    // compositor switching to the second one.
    #[test]
    fn takes_the_key_from_the_active_layout() {
        let mut compositor = Compositor::new("us,ru", "");
        assert_eq!(compositor.tap(KEY_C).unwrap().key, Key::Char('c'));
        compositor.keys.set_modifiers(0, 0, 0, 1);
        let es = compositor.keys.press(KEY_C).unwrap();
        assert_eq!((es.key, es.base), (Key::Char('\u{441}'), Some('c')));
    }

    // Exercises compose with a dead key.
    // Simulates a dead acute followed by e, by q, which no sequence
    // continues with, and by e after the focus left.
    #[test]
    fn composes_dead_keys() {
        let mut compositor = Compositor::new("de", "");
        // The dead key gives nothing, and the next key gives the composed
        // text.
        assert_eq!(compositor.tap(KEY_EQUAL), None);
        let composed = compositor.press(KEY_E).unwrap();
        assert_eq!(
            (composed.key, composed.text.as_str()),
            (Key::Char('e'), "\u{e9}")
        );
        // The release of the key gives its own text.
        assert_eq!(compositor.release(KEY_E).unwrap().text, "e");
        // A key that ends the sequence without a match is dropped, and so
        // is its release.
        assert_eq!(compositor.tap(KEY_EQUAL), None);
        assert_eq!(compositor.press(KEY_Q), None);
        assert_eq!(compositor.release(KEY_Q), None);
        assert_eq!(compositor.tap(KEY_Q).unwrap().text, "q");
        // Losing the focus drops a sequence that was started.
        assert_eq!(compositor.tap(KEY_EQUAL), None);
        compositor.keys.leave();
        assert_eq!(compositor.tap(KEY_E).unwrap().text, "e");
    }

    // Exercises repeats and releases.
    // Simulates a key held and repeated, then repeated with Shift held,
    // a key of the keypad held while Num Lock changes, a key repeated
    // after it composed, a repeat and a release of keys that rappel did
    // not see pressed, and the focus leaving.
    #[test]
    fn repeats_and_releases_only_keys_it_saw_pressed() {
        let mut compositor = Compositor::new("de", "");
        // A repeat is the press again while nothing changes.
        let press = compositor.press(KEY_A).unwrap();
        let repeat = compositor.keys.repeat(KEY_A).unwrap();
        assert_eq!(
            repeat,
            KeyEvent {
                action: KeyAction::Repeat,
                ..press.clone()
            }
        );
        // It follows the modifiers held at its time.
        compositor.press(KEY_LEFTSHIFT);
        let shifted = compositor.keys.repeat(KEY_A).unwrap();
        assert_eq!((shifted.mods, shifted.text.as_str()), (Mods::SHIFT, "A"));
        compositor.release(KEY_LEFTSHIFT);
        assert_eq!(
            compositor.release(KEY_A).unwrap().action,
            KeyAction::Release
        );
        // A key that is not held neither repeats nor is released.
        assert_eq!(compositor.keys.repeat(KEY_A), None);
        assert_eq!(compositor.release(KEY_A), None);
        // The repeats and the release of a key of the keypad keep the key
        // of its press when Num Lock changes while it is held.
        let end = Key::Keypad(KeypadKey::End);
        assert_eq!(compositor.press(KEY_KP1).unwrap().key, end);
        compositor.tap(KEY_NUMLOCK);
        assert_eq!(compositor.keys.repeat(KEY_KP1).unwrap().key, end);
        assert_eq!(compositor.release(KEY_KP1).unwrap().key, end);
        compositor.tap(KEY_NUMLOCK);
        // A key that composed repeats its own text, as compose takes only
        // presses.
        compositor.tap(KEY_EQUAL);
        assert_eq!(compositor.press(KEY_E).unwrap().text, "\u{e9}");
        assert_eq!(compositor.keys.repeat(KEY_E).unwrap().text, "e");
        compositor.release(KEY_E);
        // A dead key does not repeat.
        compositor.press(KEY_EQUAL);
        assert_eq!(compositor.keys.repeat(KEY_EQUAL), None);
        compositor.release(KEY_EQUAL);
        compositor.keys.leave();
        // Keys held when the focus leaves are not released.
        compositor.press(KEY_A);
        compositor.keys.leave();
        assert_eq!(compositor.release(KEY_A), None);
    }

    // Exercises the modifiers that go with pointer events.
    // Simulates Shift and Ctrl held while the pointer moves, Caps Lock
    // locked, and the focus leaving while both keys are held.
    #[test]
    fn gives_the_modifiers_held_for_the_pointer() {
        let mut compositor = Compositor::new("us", "");
        // Nothing held gives no modifier.
        assert_eq!(compositor.keys.mods(), Mods::default());
        // Shift and Ctrl held count, and so does Caps Lock locked.
        compositor.press(KEY_LEFTSHIFT);
        compositor.press(KEY_LEFTCTRL);
        compositor.tap(KEY_CAPSLOCK);
        assert_eq!(
            compositor.keys.mods(),
            Mods::SHIFT | Mods::CTRL | Mods::CAPS_LOCK
        );
        // Losing the focus drops the keys held and keeps the lock.
        compositor.keys.leave();
        assert_eq!(compositor.keys.mods(), Mods::CAPS_LOCK);
    }

    // Exercises when rappel repeats a key itself.
    // Simulates the compositor giving no rate, as Mutter does for
    // wl_keyboard version 10, then a rate of 25 keys a second after 600
    // ms, and a key that repeats, Shift, which does not, and a dead key.
    #[test]
    fn repeats_keys_itself_only_at_the_rate_of_the_compositor() {
        let mut compositor = Compositor::new("de", "");
        let every = (Duration::from_millis(600), Duration::from_millis(40));
        // Without a rate rappel leaves the repeats to the compositor.
        assert_eq!(compositor.keys.repeat_after(KEY_A), None);
        compositor.keys.set_repeat(0, 600);
        assert_eq!(compositor.keys.repeat_after(KEY_A), None);
        // With one, a key that the keymap repeats repeats after the delay,
        // and Shift does not.
        compositor.keys.set_repeat(25, 600);
        assert_eq!(compositor.keys.repeat_after(KEY_A), Some(every));
        assert_eq!(compositor.keys.repeat_after(KEY_LEFTSHIFT), None);
        // A dead key repeats as the keymap says, but its repeats give
        // nothing.
        assert_eq!(compositor.keys.repeat_after(KEY_EQUAL), Some(every));
        compositor.press(KEY_EQUAL);
        assert_eq!(compositor.keys.repeat(KEY_EQUAL), None);
    }

    // Exercises the timer of the repeats.
    // Simulates a key repeated three times until it is released, a
    // repeat stopped before its delay, and a repeat that the release of
    // another key leaves running.
    #[test]
    fn ticks_after_the_delay_at_the_interval_until_stopped() {
        #[derive(Default)]
        struct Ticks(Vec<Instant>);
        let mut event_loop: EventLoop<Ticks> = EventLoop::try_new().unwrap();
        let mut repeat = Repeat::new(event_loop.handle());
        let every = (Duration::from_millis(50), Duration::from_millis(10));
        let mut run = |ticks: &mut Ticks, time: Duration| {
            let end = Instant::now() + time;
            while Instant::now() < end {
                event_loop
                    .dispatch(Some(Duration::from_millis(1)), ticks)
                    .unwrap();
            }
        };
        // The first tick comes after the delay, the next ones after the
        // interval, until the tick says the key is no longer held.
        let start = Instant::now();
        let mut ticks = Ticks::default();
        repeat.start(KEY_A, every, |ticks: &mut Ticks| {
            ticks.0.push(Instant::now());
            ticks.0.len() < 3
        });
        run(&mut ticks, Duration::from_millis(200));
        assert_eq!(ticks.0.len(), 3);
        assert!(ticks.0[0] - start >= every.0);
        assert!(ticks.0[1] - ticks.0[0] >= every.1);
        assert!(ticks.0[2] - ticks.0[1] >= every.1);
        // A repeat stopped before its delay never ticks.
        let mut ticks = Ticks::default();
        repeat.start(KEY_A, every, |ticks: &mut Ticks| {
            ticks.0.push(Instant::now());
            true
        });
        repeat.stop();
        run(&mut ticks, Duration::from_millis(100));
        assert!(ticks.0.is_empty());
        // The release of another key leaves the repeat running, and the
        // release of its own key stops it.
        repeat.start(KEY_A, every, |ticks: &mut Ticks| {
            ticks.0.push(Instant::now());
            true
        });
        repeat.stop_key(KEY_E);
        run(&mut ticks, Duration::from_millis(100));
        assert!(!ticks.0.is_empty());
        repeat.stop_key(KEY_A);
        let count = ticks.0.len();
        run(&mut ticks, Duration::from_millis(50));
        assert_eq!(ticks.0.len(), count);
    }

    // Exercises which key rappel repeats.
    // Simulates a rate of 100 keys a second after 20 ms, a held key,
    // Shift pressed while it repeats, then a second key pressed, and the
    // release of both.
    #[test]
    fn repeats_the_last_key_pressed_that_repeats_until_its_release() {
        let mut compositor = Compositor::new("us", "");
        compositor.keys.set_repeat(100, 20);
        let mut event_loop: EventLoop<Vec<u32>> = EventLoop::try_new().unwrap();
        let mut repeat = Repeat::new(event_loop.handle());
        let mut run = |ticks: &mut Vec<u32>, wanted: usize| {
            ticks.clear();
            let time = if wanted > 0 { 1000 } else { 60 };
            let end = Instant::now() + Duration::from_millis(time);
            while Instant::now() < end && (wanted == 0 || ticks.len() < wanted) {
                event_loop
                    .dispatch(Some(Duration::from_millis(1)), ticks)
                    .unwrap();
            }
        };
        let tick = |code| {
            move |ticks: &mut Vec<u32>| {
                ticks.push(code);
                true
            }
        };
        let mut ticks = Vec::new();
        // A held key repeats.
        let a = repeat.press(&mut compositor.keys, KEY_A, tick(KEY_A));
        assert!(a.is_some());
        run(&mut ticks, 3);
        assert_eq!(ticks, [KEY_A; 3]);
        // Shift, which does not repeat, leaves the repeat running.
        repeat.press(&mut compositor.keys, KEY_LEFTSHIFT, tick(KEY_LEFTSHIFT));
        run(&mut ticks, 3);
        assert_eq!(ticks, [KEY_A; 3]);
        repeat.release(&mut compositor.keys, KEY_LEFTSHIFT);
        // A second key that repeats takes the repeat over, and the release
        // of the first key leaves it running.
        repeat.press(&mut compositor.keys, KEY_E, tick(KEY_E));
        repeat.release(&mut compositor.keys, KEY_A);
        run(&mut ticks, 3);
        assert_eq!(ticks, [KEY_E; 3]);
        // The release of the key that repeats stops the repeat.
        assert!(repeat.release(&mut compositor.keys, KEY_E).is_some());
        run(&mut ticks, 0);
        assert!(ticks.is_empty());
    }

    // Exercises reading the keymap that the compositor sends.
    // Simulates a keymap file with a trailing NUL whose offset another
    // reader moved to its end, and a size larger than the file.
    #[test]
    fn reads_the_keymap_from_its_file() {
        let context = xkb::Context::new(xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
        let mut text = names(&context, "us", "").get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
        text.push('\0');
        let path = env::temp_dir().join(format!("rappel-keymap-{}", std::process::id()));
        let mut file = File::options()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        file.seek(SeekFrom::End(0)).unwrap();
        let size = u32::try_from(text.len()).unwrap();
        // The keymap compiles, whatever the offset of the file.
        let mut keys = Keys::with_compose(context, None);
        keys.read_keymap(file.try_clone().unwrap(), size);
        assert_eq!(keys.press(KEY_A).unwrap().text, "a");
        // A size larger than the file drops the keymap, and keys with it.
        keys.read_keymap(file, size + 1);
        assert_eq!(keys.press(KEY_A), None);
    }

    // Exercises keys before the first keymap.
    // Simulates a press and a release before the compositor sends one.
    #[test]
    fn drops_keys_before_the_keymap() {
        let context = xkb::Context::new(xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
        let mut keys = Keys::with_compose(context, None);
        assert_eq!(keys.press(KEY_A), None);
        assert_eq!(keys.release(KEY_A), None);
    }

    // Exercises the key that a name of xkbcommon gives.
    // Simulates names that a user writes for a key: a letter in either
    // case, a digit, a sign, a key of the keypad, a key without text, a
    // letter that is not ASCII and a modifier, and names that give no key.
    #[test]
    fn finds_a_key_by_its_name() {
        // Each name gives the key that rappel reports for its symbol.
        assert_eq!(key_named("t"), Some(Key::Char('t')));
        assert_eq!(key_named("T"), Some(Key::Char('T')));
        assert_eq!(key_named("3"), Some(Key::Char('3')));
        assert_eq!(key_named("minus"), Some(Key::Char('-')));
        assert_eq!(key_named("KP_1"), Some(Key::Keypad(KeypadKey::One)));
        assert_eq!(key_named("Page_Up"), Some(Key::PageUp));
        assert_eq!(key_named("Return"), Some(Key::Enter));
        assert_eq!(key_named("F5"), Some(Key::F(5)));
        assert_eq!(key_named("Cyrillic_es"), Some(Key::Char('\u{441}')));
        let shift = Key::Modifier(ModifierKey::LeftShift);
        assert_eq!(key_named("Shift_L"), Some(shift));
        // A name that xkbcommon lacks, one in the wrong case, an empty one,
        // one with a NUL, which a KDL string can hold, and a symbol that
        // rappel does not report give none.
        assert_eq!(key_named("Ctrl"), None);
        assert_eq!(key_named("page_up"), None);
        assert_eq!(key_named(""), None);
        assert_eq!(key_named("Page_Up\0"), None);
        assert_eq!(key_named("XF86MonBrightnessUp"), None);
    }
}
