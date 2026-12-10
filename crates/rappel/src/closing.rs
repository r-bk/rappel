use rappel_store::TabId;
use rappel_ui::{Question, QuestionColors, QuestionRow, QuestionView, Response};

use crate::{
    pane::Pane,
    tab::{Owner, Tab},
};

const BODY: &str = "Some processes are still running.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    Tab(TabId),
    Pane(Owner),
    Quit,
    Restart,
    Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Nothing,
    Close(TabId),
    ClosePane(Owner),
    Quit,
    Restart,
}

pub struct Closer {
    pub view: QuestionView,
    asking: Option<(Closing, Vec<(Owner, QuestionRow)>)>,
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

    pub fn ask(&mut self, closing: Closing, busy: Vec<(Owner, QuestionRow)>, keyed: bool) -> bool {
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

    pub fn answer(&mut self, response: Response) -> Answer {
        let Some((closing, _)) = self.asking.take() else {
            return Answer::Nothing;
        };
        match (response, closing) {
            (Response::Cancel, _) => Answer::Nothing,
            (Response::Confirm, Closing::Tab(id)) => Answer::Close(id),
            (Response::Confirm, Closing::Pane(owner)) => Answer::ClosePane(owner),
            (Response::Confirm, Closing::Quit | Closing::Window) => Answer::Quit,
            (Response::Confirm, Closing::Restart) => Answer::Restart,
        }
    }

    pub fn forget(&mut self, alive: impl Fn(Owner) -> bool) -> bool {
        let Some((closing, busy)) = &mut self.asking else {
            return false;
        };
        let before = busy.len();
        busy.retain(|(owner, _)| alive(*owner));
        if busy.len() == before {
            return false;
        }
        match busy.is_empty() {
            true => self.asking = None,
            false => self.view.open(question(*closing, busy), false),
        }
        true
    }
}

pub fn busy_panes(tabs: &[Tab], asked: impl Fn(usize, &Pane) -> bool) -> Vec<(Owner, QuestionRow)> {
    let asked = &asked;
    tabs.iter()
        .enumerate()
        .flat_map(|(place, tab)| {
            tab.panes
                .iter()
                .filter(move |pane| asked(place, pane))
                .filter_map(move |pane| {
                    let busy = pane.busy()?;
                    let title = match busy.command.is_empty() {
                        true => tab.label().to_owned(),
                        false => busy.command,
                    };
                    let subtitle = format!("Process {}", busy.pid);
                    let owner = Owner {
                        tab: tab.id,
                        pane: pane.pid,
                    };
                    Some((owner, QuestionRow { title, subtitle }))
                })
        })
        .collect()
}

fn question(closing: Closing, busy: &[(Owner, QuestionRow)]) -> Question {
    let heading = match closing {
        Closing::Tab(_) => "Close Tab?",
        Closing::Pane(_) => "Close Pane?",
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

    fn owner(tab: TabId, pane: u32) -> Owner {
        Owner { tab, pane }
    }

    fn closer() -> Closer {
        Closer::new(Theme::gnome(ColorScheme::Dark, None, false).question)
    }

    // Exercises the words of the question.
    // Simulates closing a tab that runs one program, closing a pane that
    // runs one, quitting with two busy panes, restarting with one, and
    // closing the window of window mode with one.
    #[test]
    fn names_what_closes_and_offers_close_all_for_several() {
        let tab = TabId::new();
        let one = [(owner(tab, 10), row("sleep 9"))];
        let two = [
            (owner(tab, 10), row("sleep 9")),
            (owner(tab, 11), row("vim")),
        ];
        let asked = question(Closing::Tab(tab), &one);
        assert_eq!(
            (asked.heading.as_str(), asked.confirm.as_str()),
            ("Close Tab?", "Close")
        );
        assert_eq!(asked.body, "Some processes are still running.");
        assert_eq!(asked.rows, [row("sleep 9")]);
        let asked = question(Closing::Pane(owner(tab, 10)), &one);
        assert_eq!(
            (asked.heading.as_str(), asked.confirm.as_str()),
            ("Close Pane?", "Close")
        );
        let asked = question(Closing::Quit, &two);
        assert_eq!(
            (asked.heading.as_str(), asked.confirm.as_str()),
            ("Quit rappel?", "Close All")
        );
        assert_eq!(asked.rows, [row("sleep 9"), row("vim")]);
        let asked = question(Closing::Restart, &one);
        assert_eq!(
            (asked.heading.as_str(), asked.confirm.as_str()),
            ("Restart rappel?", "Close")
        );
        let asked = question(Closing::Window, &one);
        assert_eq!(asked.heading, "Close Window?");
    }

    // Exercises what an answer does.
    // Simulates no busy pane, Cancel, and Close of a tab, of a pane, of a
    // quit and of a restart.
    #[test]
    fn closes_or_quits_only_on_confirm() {
        let tab = TabId::new();
        let busy = || vec![(owner(tab, 10), row("sleep 9"))];
        let mut closer = closer();
        // Without a busy pane, nothing is asked.
        assert!(!closer.ask(Closing::Quit, Vec::new(), false));
        assert!(!closer.is_asking());
        // Cancel closes the question and nothing else.
        assert!(closer.ask(Closing::Tab(tab), busy(), false));
        assert_eq!(closer.answer(Response::Cancel), Answer::Nothing);
        assert!(!closer.is_asking());
        // Close closes the tab, or the pane, that the question names.
        closer.ask(Closing::Tab(tab), busy(), false);
        assert_eq!(closer.answer(Response::Confirm), Answer::Close(tab));
        closer.ask(Closing::Pane(owner(tab, 10)), busy(), false);
        assert_eq!(
            closer.answer(Response::Confirm),
            Answer::ClosePane(owner(tab, 10))
        );
        // Close of a quit quits.
        closer.ask(Closing::Quit, busy(), true);
        assert_eq!(closer.answer(Response::Confirm), Answer::Quit);
        assert_eq!(closer.answer(Response::Confirm), Answer::Nothing);
        // Close of a restart restarts.
        closer.ask(Closing::Restart, busy(), false);
        assert_eq!(closer.answer(Response::Confirm), Answer::Restart);
    }

    // Exercises busy panes that close while the question shows.
    // Simulates the pane of a question about one pane closing, one of the
    // two busy panes of a tab that is asked about closing, then the
    // other, and the panes of two tabs of a quit closing.
    #[test]
    fn forgets_the_panes_that_close_meanwhile() {
        let (tab, other) = (TabId::new(), TabId::new());
        let mut closer = closer();
        // The question about a pane goes with the pane.
        let pane = owner(tab, 10);
        closer.ask(Closing::Pane(pane), vec![(pane, row("sleep 9"))], false);
        assert!(!closer.forget(|left| left != owner(other, 20)));
        assert!(closer.is_asking());
        assert!(closer.forget(|left| left != pane));
        assert!(!closer.is_asking());
        // The question about a tab drops the rows of the panes that
        // closed, and goes with the last one.
        let busy = vec![
            (owner(tab, 10), row("sleep 9")),
            (owner(tab, 11), row("vim")),
        ];
        closer.ask(Closing::Tab(tab), busy, false);
        assert!(closer.forget(|left| left.pane != 10));
        assert!(closer.is_asking());
        assert!(closer.forget(|_| false));
        assert!(!closer.is_asking());
        // The question of a quit does the same across tabs.
        let busy = vec![
            (owner(tab, 10), row("sleep 9")),
            (owner(other, 20), row("vim")),
        ];
        closer.ask(Closing::Quit, busy, false);
        assert!(closer.forget(|left| left.tab != tab));
        assert!(closer.is_asking());
        assert_eq!(closer.answer(Response::Confirm), Answer::Quit);
        closer.ask(Closing::Quit, vec![(owner(other, 20), row("vim"))], false);
        assert!(closer.forget(|_| false));
        assert!(!closer.is_asking());
    }
}
