use std::ops::Range;

use wayland_client::{Proxy, WEnum, protocol::wl_surface::WlSurface};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::{
    ContentHint, ContentPurpose, PreeditHint, ZwpTextInputV3,
};

const PREEDIT_SHOWN: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    pub caret: Option<Range<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputPurpose {
    Terminal,
    Field,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caret {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextInput {
    pub purpose: InputPurpose,
    pub caret: Caret,
}

pub(crate) struct Ime {
    input: ZwpTextInputV3,
    focus: Option<WlSurface>,
    sent: Option<TextInput>,
    composing: Composing,
}

pub(crate) enum Applied {
    Committed(String),
    Preedit(Option<Preedit>),
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Nothing,
    Disable,
    Enable(TextInput),
    Move(TextInput),
}

#[derive(Default)]
struct Composing {
    preedit: Option<Preedit>,
    selection: Option<(u32, u32)>,
    commit: Option<String>,
    shown: Option<Preedit>,
}

impl Ime {
    pub(crate) fn new(input: ZwpTextInputV3) -> Ime {
        Ime {
            input,
            focus: None,
            sent: None,
            composing: Composing::default(),
        }
    }

    pub(crate) fn input(&self) -> &ZwpTextInputV3 {
        &self.input
    }

    pub(crate) fn focus(&self) -> Option<&WlSurface> {
        self.focus.as_ref()
    }

    pub(crate) fn enter(&mut self, surface: WlSurface) {
        self.focus = Some(surface);
        self.sent = None;
    }

    pub(crate) fn leave(&mut self) -> Option<Applied> {
        self.focus = None;
        self.sent = None;
        self.composing.clear()
    }

    pub(crate) fn update(&mut self, wanted: Option<TextInput>) -> (bool, Option<Applied>) {
        let wanted = wanted.filter(|_| self.focus.is_some());
        let input = &self.input;
        let composing = self.composing.shown.is_some();
        let (sent, ended) = match change(self.sent, wanted, composing) {
            Change::Nothing => return (false, None),
            Change::Disable => {
                input.disable();
                input.commit();
                self.sent = None;
                return (false, self.composing.clear());
            }
            Change::Enable(wanted) => {
                input.enable();
                let (hint, purpose) = match wanted.purpose {
                    InputPurpose::Terminal if input.version() >= PREEDIT_SHOWN => {
                        (ContentHint::PreeditShown, ContentPurpose::Terminal)
                    }
                    InputPurpose::Terminal => (ContentHint::None, ContentPurpose::Terminal),
                    InputPurpose::Field => (ContentHint::None, ContentPurpose::Normal),
                };
                input.set_content_type(hint, purpose);
                (wanted, self.composing.clear())
            }
            Change::Move(wanted) => (wanted, None),
        };
        let Caret {
            x,
            y,
            width,
            height,
        } = sent.caret;
        input.set_cursor_rectangle(x, y, width, height);
        input.commit();
        self.sent = Some(sent);
        (true, ended)
    }

    pub(crate) fn set_preedit(&mut self, text: Option<String>, begin: i32, end: i32) {
        self.composing.set_preedit(text, begin, end);
    }

    pub(crate) fn set_hint(&mut self, start: u32, end: u32, hint: WEnum<PreeditHint>) {
        self.composing.set_hint(start, end, hint);
    }

    pub(crate) fn set_commit(&mut self, text: Option<String>) {
        self.composing.commit = text;
    }

    pub(crate) fn done(&mut self) -> Vec<Applied> {
        self.composing.done()
    }
}

impl Drop for Ime {
    fn drop(&mut self) {
        self.input.destroy();
    }
}

impl Composing {
    fn set_preedit(&mut self, text: Option<String>, begin: i32, end: i32) {
        self.preedit = text.filter(|text| !text.is_empty()).map(|text| Preedit {
            caret: caret(&text, begin, end),
            text,
        });
    }

    fn set_hint(&mut self, start: u32, end: u32, hint: WEnum<PreeditHint>) {
        if hint == WEnum::Value(PreeditHint::Selection) {
            self.selection.get_or_insert((start, end));
        }
    }

    fn done(&mut self) -> Vec<Applied> {
        let mut applied = Vec::new();
        if let Some(text) = self.commit.take().filter(|text| !text.is_empty()) {
            applied.push(Applied::Committed(text));
        }
        let mut preedit = self.preedit.take();
        let selection = self.selection.take();
        if let (Some(preedit), Some((start, end))) = (&mut preedit, selection)
            && preedit.caret.as_ref().is_none_or(Range::is_empty)
            && let Some(selected) = range(&preedit.text, start, end).filter(|r| !r.is_empty())
        {
            preedit.caret = Some(selected);
        }
        if preedit != self.shown {
            self.shown.clone_from(&preedit);
            applied.push(Applied::Preedit(preedit));
        }
        applied
    }

    fn clear(&mut self) -> Option<Applied> {
        self.preedit = None;
        self.selection = None;
        self.commit = None;
        self.shown.take().map(|_| Applied::Preedit(None))
    }
}

fn change(sent: Option<TextInput>, wanted: Option<TextInput>, composing: bool) -> Change {
    match (sent, wanted) {
        (None, None) => Change::Nothing,
        (Some(_), None) => Change::Disable,
        (None, Some(wanted)) => Change::Enable(wanted),
        (Some(sent), Some(wanted)) if sent.purpose != wanted.purpose => Change::Enable(wanted),
        (Some(sent), Some(wanted)) if composing && sent.caret != wanted.caret => {
            Change::Move(wanted)
        }
        (Some(_), Some(_)) => Change::Nothing,
    }
}

fn caret(text: &str, begin: i32, end: i32) -> Option<Range<usize>> {
    range(text, u32::try_from(begin).ok()?, u32::try_from(end).ok()?)
}

fn range(text: &str, begin: u32, end: u32) -> Option<Range<usize>> {
    let begin = usize::try_from(begin).ok()?;
    let end = usize::try_from(end).ok()?;
    (begin <= end && text.is_char_boundary(begin) && text.is_char_boundary(end))
        .then_some(begin..end)
}

#[cfg(test)]
mod tests {
    use wayland_client::WEnum;

    use super::{
        Applied, Caret, Change, Composing, InputPurpose, Preedit, PreeditHint, TextInput, caret,
        change,
    };

    fn input(purpose: InputPurpose, x: i32) -> TextInput {
        TextInput {
            purpose,
            caret: Caret {
                x,
                y: 0,
                width: 8,
                height: 18,
            },
        }
    }

    fn applied(applied: Vec<Applied>) -> Vec<String> {
        applied
            .into_iter()
            .map(|applied| match applied {
                Applied::Committed(text) => format!("commit {text}"),
                Applied::Preedit(Some(preedit)) => format!("preedit {}", preedit.text),
                Applied::Preedit(None) => "no preedit".to_owned(),
            })
            .collect()
    }

    // Exercises the caret of a preedit: byte offsets inside the text and on
    // whole characters give it, -1 hides it, and offsets that cut a
    // character, pass the end or come in the wrong order hide it too.
    // Simulates the offsets that an input method sends with a preedit.
    #[test]
    fn takes_a_caret_on_whole_characters_only() {
        let text = "a\u{65e5}b";
        assert_eq!(caret(text, 0, 0), Some(0..0));
        assert_eq!(caret(text, 1, 4), Some(1..4));
        assert_eq!(caret(text, 5, 5), Some(5..5));
        assert_eq!(caret(text, -1, -1), None);
        assert_eq!(caret(text, 2, 2), None);
        assert_eq!(caret(text, 4, 6), None);
        assert_eq!(caret(text, 4, 1), None);
    }

    // Exercises what rappel sends when what has the keys changes: it
    // enables text input for a first input and for a new purpose, moves
    // the cursor rectangle when the caret moves while a preedit shows,
    // sends nothing when nothing changes or when the caret moves without a
    // preedit, and disables text input when nothing takes text.
    // Simulates typing in the terminal, then composing there, then the
    // search field, then a question.
    #[test]
    fn enables_moves_and_disables_text_input() {
        let terminal = input(InputPurpose::Terminal, 0);
        let moved = input(InputPurpose::Terminal, 8);
        let field = input(InputPurpose::Field, 8);
        assert_eq!(
            change(None, Some(terminal), false),
            Change::Enable(terminal)
        );
        assert_eq!(
            change(Some(terminal), Some(terminal), true),
            Change::Nothing
        );
        assert_eq!(change(Some(terminal), Some(moved), false), Change::Nothing);
        assert_eq!(
            change(Some(terminal), Some(moved), true),
            Change::Move(moved)
        );
        assert_eq!(
            change(Some(moved), Some(field), false),
            Change::Enable(field)
        );
        assert_eq!(change(Some(field), None, false), Change::Disable);
        assert_eq!(change(None, None, false), Change::Nothing);
    }

    // Exercises the double buffering of the protocol: text and a preedit
    // apply only at done, the commit before the preedit, an unchanged
    // preedit is not reported again, and a done without a preedit ends the
    // one shown.
    // Simulates an input method that composes, commits and composes again.
    #[test]
    fn applies_text_and_preedit_at_done() {
        let mut composing = Composing::default();
        // A preedit waits for done.
        composing.set_preedit(Some("k".to_owned()), 1, 1);
        assert_eq!(applied(composing.done()), ["preedit k"]);
        // The same preedit again reports nothing.
        composing.set_preedit(Some("k".to_owned()), 1, 1);
        assert!(composing.done().is_empty());
        // A commit with a new preedit reports both, the commit first.
        composing.commit = Some("\u{304b}".to_owned());
        composing.set_preedit(Some("s".to_owned()), 1, 1);
        assert_eq!(applied(composing.done()), ["commit \u{304b}", "preedit s"]);
        // A done without a preedit ends the one shown.
        assert_eq!(applied(composing.done()), ["no preedit"]);
        assert_eq!(composing.shown, None::<Preedit>);
    }

    // Exercises the segment that an input method selects in a preedit, which
    // GNOME Shell sends as a preedit hint while the caret range stays
    // empty: the first selection hint becomes the range of the caret, a
    // range that the preedit itself gives wins, and other hints and hints
    // that cut a character change nothing.
    // Simulates a Japanese input method that converts the second of two
    // segments, as Mutter 51 sends it to a client of version 2.
    #[test]
    fn takes_the_selected_segment_from_a_preedit_hint() {
        let text = "\u{65e5}\u{672c}\u{8a9e}";
        let caret_of = |applied: Vec<Applied>| match applied.into_iter().last() {
            Some(Applied::Preedit(Some(preedit))) => preedit.caret,
            _ => panic!("no preedit"),
        };
        let mut composing = Composing::default();
        // The caret is empty and the hints mark the whole text and its
        // second character as selected: the selection becomes the caret.
        composing.set_preedit(Some(text.to_owned()), 6, 6);
        composing.set_hint(0, 9, WEnum::Value(PreeditHint::Whole));
        composing.set_hint(3, 6, WEnum::Value(PreeditHint::Selection));
        assert_eq!(caret_of(composing.done()), Some(3..6));
        // A hint applies to its preedit only: the next one has none.
        composing.set_preedit(Some(text.to_owned()), 9, 9);
        assert_eq!(caret_of(composing.done()), Some(9..9));
        // A range from the preedit itself wins over the hint.
        composing.set_preedit(Some(text.to_owned()), 0, 3);
        composing.set_hint(3, 6, WEnum::Value(PreeditHint::Selection));
        assert_eq!(caret_of(composing.done()), Some(0..3));
        // A selection that cuts a character is dropped.
        composing.set_preedit(Some(text.to_owned()), 6, 6);
        composing.set_hint(4, 6, WEnum::Value(PreeditHint::Selection));
        assert_eq!(caret_of(composing.done()), Some(6..6));
    }

    // Exercises the leave of the focus: it drops what waits for done and
    // ends a preedit that shows.
    // Simulates the user switching to another window while composing.
    #[test]
    fn ends_the_preedit_when_the_focus_leaves() {
        let mut composing = Composing::default();
        // Show a preedit, then let a commit wait.
        composing.set_preedit(Some("k".to_owned()), 1, 1);
        composing.done();
        composing.commit = Some("x".to_owned());
        // The leave ends the preedit, and the next done commits nothing.
        assert_eq!(
            applied(composing.clear().into_iter().collect()),
            ["no preedit"]
        );
        assert!(composing.done().is_empty());
    }
}
