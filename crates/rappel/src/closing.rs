use rappel_store::TabId;
use rappel_ui::{Question, QuestionColors, QuestionRow, QuestionView, Response};

use crate::{pane::Pane, tab::Tab};

const BODY: &str = "Some processes are still running.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    Tab(TabId),
    Quit,
    Restart,
    Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Nothing,
    Close(usize),
    Quit,
    Restart,
}

pub struct Closer {
    pub view: QuestionView,
    asking: Option<(Closing, Vec<(TabId, QuestionRow)>)>,
}

impl Closer {
    pub fn new(colors: QuestionColors) -> Closer {
        Closer {
            view: QuestionView::new(colors),
            asking: None,
        }
    }

    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    pub fn ask(&mut self, closing: Closing, busy: Vec<(TabId, QuestionRow)>, keyed: bool) -> bool {
        if busy.is_empty() {
            return false;
        }
        self.view.open(question(closing, &busy), keyed);
        self.asking = Some((closing, busy));
        true
    }

    pub fn cancel(&mut self) {
        self.asking = None;
    }

    pub fn answer(&mut self, response: Response, place: impl Fn(TabId) -> Option<usize>) -> Answer {
        let Some((closing, _)) = self.asking.take() else {
            return Answer::Nothing;
        };
        match (response, closing) {
            (Response::Cancel, _) => Answer::Nothing,
            (Response::Confirm, Closing::Tab(id)) => {
                place(id).map_or(Answer::Nothing, Answer::Close)
            }
            (Response::Confirm, Closing::Quit | Closing::Window) => Answer::Quit,
            (Response::Confirm, Closing::Restart) => Answer::Restart,
        }
    }

    pub fn forget(&mut self, alive: impl Fn(TabId) -> bool) -> bool {
        let Some((closing, busy)) = &mut self.asking else {
            return false;
        };
        let before = busy.len();
        busy.retain(|(id, _)| alive(*id));
        if busy.len() == before {
            return false;
        }
        match (closing, busy.is_empty()) {
            (Closing::Tab(_), _) | (_, true) => self.asking = None,
            (closing, false) => self.view.open(question(*closing, busy), false),
        }
        true
    }
}

pub fn busy_tabs(
    tabs: &[Tab],
    places: impl IntoIterator<Item = usize>,
) -> Vec<(TabId, QuestionRow)> {
    places
        .into_iter()
        .filter_map(|place| {
            let tab = tabs.get(place)?;
            let busy = tab.panes.iter().find_map(Pane::busy)?;
            let title = match busy.command.is_empty() {
                true => tab.label().to_owned(),
                false => busy.command,
            };
            let subtitle = format!("Process {}", busy.pid);
            Some((tab.id, QuestionRow { title, subtitle }))
        })
        .collect()
}

fn question(closing: Closing, busy: &[(TabId, QuestionRow)]) -> Question {
    let heading = match closing {
        Closing::Tab(_) => "Close Tab?",
        Closing::Quit => "Quit rappel?",
        Closing::Restart => "Restart rappel?",
        Closing::Window => "Close Window?",
    };
    let confirm = match busy.len() {
        1 => "Close",
        _ => "Close All",
    };
    Question {
        heading: heading.to_owned(),
        body: BODY.to_owned(),
        confirm: confirm.to_owned(),
        rows: busy.iter().map(|(_, row)| row.clone()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use rappel_ui::Theme;
    use rappel_vt::ColorScheme;

    use super::*;

    fn row(name: &str) -> QuestionRow {
        QuestionRow {
            title: name.to_owned(),
            subtitle: "Process 7".to_owned(),
        }
    }

    fn closer() -> Closer {
        Closer::new(Theme::gnome(ColorScheme::Dark, None, false).question)
    }

    // Exercises the words of the question.
    // Simulates closing a tab that runs one program, quitting with two
    // busy tabs, restarting with one, and closing the window of window
    // mode with one.
    #[test]
    fn names_what_closes_and_offers_close_all_for_several() {
        let (first, second) = (TabId::new(), TabId::new());
        let one = [(first, row("sleep 9"))];
        let two = [(first, row("sleep 9")), (second, row("vim"))];
        let asked = question(Closing::Tab(first), &one);
        assert_eq!(
            (asked.heading.as_str(), asked.confirm.as_str()),
            ("Close Tab?", "Close")
        );
        assert_eq!(asked.body, "Some processes are still running.");
        assert_eq!(asked.rows, [row("sleep 9")]);
        let asked = question(Closing::Quit, &two);
        assert_eq!(
            (asked.heading.as_str(), asked.confirm.as_str()),
            ("Quit rappel?", "Close All")
        );
        assert_eq!(asked.rows.len(), 2);
        let asked = question(Closing::Restart, &one);
        assert_eq!(
            (asked.heading.as_str(), asked.confirm.as_str()),
            ("Restart rappel?", "Close")
        );
        let asked = question(Closing::Window, &one);
        assert_eq!(asked.heading, "Close Window?");
    }

    // Exercises what an answer does.
    // Simulates no busy tab, Cancel, Close for a tab that is still there
    // and for one that closed meanwhile, and Close of a quit and of a
    // restart.
    #[test]
    fn closes_or_quits_only_on_confirm() {
        let tab = TabId::new();
        let mut closer = closer();
        // Without a busy tab, nothing is asked.
        assert!(!closer.ask(Closing::Quit, Vec::new(), false));
        assert!(!closer.is_asking());
        // Cancel closes the question and nothing else.
        assert!(closer.ask(Closing::Tab(tab), vec![(tab, row("sleep 9"))], false));
        assert_eq!(
            closer.answer(Response::Cancel, |_| Some(2)),
            Answer::Nothing
        );
        assert!(!closer.is_asking());
        // Close closes the tab at its place now.
        closer.ask(Closing::Tab(tab), vec![(tab, row("sleep 9"))], false);
        assert_eq!(
            closer.answer(Response::Confirm, |_| Some(2)),
            Answer::Close(2)
        );
        closer.ask(Closing::Tab(tab), vec![(tab, row("sleep 9"))], false);
        assert_eq!(closer.answer(Response::Confirm, |_| None), Answer::Nothing);
        // Close of a quit quits.
        closer.ask(Closing::Quit, vec![(tab, row("sleep 9"))], true);
        assert_eq!(closer.answer(Response::Confirm, |_| None), Answer::Quit);
        assert_eq!(closer.answer(Response::Confirm, |_| None), Answer::Nothing);
        // Close of a restart restarts.
        closer.ask(Closing::Restart, vec![(tab, row("sleep 9"))], false);
        assert_eq!(closer.answer(Response::Confirm, |_| None), Answer::Restart);
    }

    // Exercises busy tabs that close while the question shows.
    // Simulates the tab of a question about one tab closing, one of two
    // busy tabs of a quit closing, then the other.
    #[test]
    fn forgets_the_tabs_that_close_meanwhile() {
        let (tab, other) = (TabId::new(), TabId::new());
        let mut closer = closer();
        // The question about a tab goes with the tab.
        closer.ask(Closing::Tab(tab), vec![(tab, row("sleep 9"))], false);
        assert!(!closer.forget(|id| id != other));
        assert!(closer.is_asking());
        assert!(closer.forget(|id| id != tab));
        assert!(!closer.is_asking());
        // The question of a quit drops the rows of the tabs that closed,
        // and goes with the last one.
        let busy = vec![(tab, row("sleep 9")), (other, row("vim"))];
        closer.ask(Closing::Quit, busy, false);
        assert!(closer.forget(|id| id != tab));
        assert!(closer.is_asking());
        assert_eq!(closer.answer(Response::Confirm, |_| None), Answer::Quit);
        closer.ask(Closing::Quit, vec![(other, row("vim"))], false);
        assert!(closer.forget(|_| false));
        assert!(!closer.is_asking());
    }
}
