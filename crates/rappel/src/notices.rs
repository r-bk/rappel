use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use rappel_linux::Notice;
use rappel_store::TabId;

use crate::busy::Ringer;

const GAP: Duration = Duration::from_secs(1);
const TITLE_CHARS: usize = 256;
const BODY_CHARS: usize = 1024;

#[derive(Default)]
pub struct Notices {
    posted: HashMap<TabId, Instant>,
    waiting: HashMap<TabId, Notice>,
}

impl Notices {
    pub fn post(
        &mut self,
        tab: TabId,
        (title, body): (&str, &str),
        now: Instant,
    ) -> Option<Notice> {
        let notice = Notice {
            id: tab.to_string(),
            title: cut(title, TITLE_CHARS),
            body: cut(body, BODY_CHARS),
        };
        match self.posted.get(&tab) {
            Some(&at) if now.duration_since(at) < GAP => {
                self.waiting.insert(tab, notice);
                None
            }
            _ => {
                self.waiting.remove(&tab);
                self.posted.insert(tab, now);
                Some(notice)
            }
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.waiting
            .keys()
            .filter_map(|tab| self.posted.get(tab))
            .map(|&at| at + GAP)
            .min()
    }

    pub fn due(&mut self, now: Instant) -> Vec<Notice> {
        let posted = &mut self.posted;
        let due: Vec<(TabId, Notice)> = self
            .waiting
            .extract_if(|tab, _| {
                posted
                    .get(tab)
                    .is_none_or(|&at| now.duration_since(at) >= GAP)
            })
            .collect();
        let waiting = &self.waiting;
        posted.retain(|tab, &mut at| now.duration_since(at) < GAP || waiting.contains_key(tab));
        due.into_iter()
            .map(|(tab, notice)| {
                posted.insert(tab, now);
                notice
            })
            .collect()
    }
}

pub fn take_turn(last: &mut Option<Instant>, now: Instant, gap: Duration) -> bool {
    if last.is_some_and(|at| now.duration_since(at) < gap) {
        return false;
    }
    *last = Some(now);
    true
}

pub fn bell_body(ringer: Option<&Ringer>) -> String {
    match ringer {
        Some(Ringer::Program(program)) => format!("{program} rang the bell"),
        Some(Ringer::Wrapper(wrapper)) => format!("The bell rang while {wrapper} runs"),
        None => "The bell rang".to_owned(),
    }
}

fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the pace of the notifications: a tab posts at once, then at
    // most once a second, the newest notice of the second waiting for its
    // end, while another tab posts on its own pace; the title and the body
    // are cut at a character.
    // Simulates a program that posts three notifications in a row in one
    // tab, one in another, one more as the waiting one falls due, and one
    // with a long title and body.
    #[test]
    fn posts_at_most_once_a_second_per_tab() {
        let mut notices = Notices::default();
        let (a, b) = (TabId::new(), TabId::new());
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        // The first notice goes at once, with the tab's id.
        let first = notices.post(a, ("t", "1"), start).unwrap();
        assert_eq!((first.id, first.body), (a.to_string(), "1".to_owned()));
        assert_eq!(notices.deadline(), None);
        // Two more within the second wait, the newer replacing the older.
        assert_eq!(notices.post(a, ("t", "2"), ms(100)), None);
        assert_eq!(notices.post(a, ("t", "3"), ms(200)), None);
        assert_eq!(notices.deadline(), Some(ms(1000)));
        // Another tab posts at once all the same.
        assert!(notices.post(b, ("t", "4"), ms(300)).is_some());
        // Before the end of the second nothing is due; at its end the
        // newest is, and the next second starts then.
        assert!(notices.due(ms(999)).is_empty());
        let due = notices.due(ms(1000));
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].body, "3");
        assert_eq!(notices.deadline(), None);
        assert_eq!(notices.post(a, ("t", "5"), ms(1500)), None);
        assert_eq!(notices.deadline(), Some(ms(2000)));
        // A tab that posted more than a second ago posts at once.
        assert!(notices.post(b, ("t", "6"), ms(1400)).is_some());
        // A notice that posts at once, though the one that waited was not
        // taken yet, leaves nothing waiting to replace it later.
        assert!(notices.post(a, ("t", "7"), ms(2000)).is_some());
        assert_eq!(notices.deadline(), None);
        assert!(notices.due(ms(3000)).is_empty());
        // The title and the body are cut at a character.
        let long = "\u{e9}".repeat(2000);
        let cut = notices
            .post(TabId::new(), (&long, &long), ms(1600))
            .unwrap();
        assert_eq!(cut.title.chars().count(), TITLE_CHARS);
        assert_eq!(cut.body.chars().count(), BODY_CHARS);
    }

    // Exercises the body of the bell notification.
    // Simulates a bell in a tab where a program runs, in one where sudo
    // runs a program that rappel cannot find, and in one where rappel cannot
    // read the program.
    #[test]
    fn names_the_program_of_the_tab() {
        // A program is named as the one that rang.
        let program = Ringer::Program("claude".into());
        assert_eq!(bell_body(Some(&program)), "claude rang the bell");
        // A wrapper is named as what runs, not as the one that rang.
        let wrapper = Ringer::Wrapper("sudo".into());
        assert_eq!(bell_body(Some(&wrapper)), "The bell rang while sudo runs");
        // Without either, the body says only that the bell rang.
        assert_eq!(bell_body(None), "The bell rang");
    }

    // Exercises the pace of the bell: it rings at once, then not again
    // until the gap has passed.
    // Simulates a program that rings the bell in a loop.
    #[test]
    fn rings_at_most_once_a_gap() {
        let mut rung = None;
        let start = Instant::now();
        let gap = Duration::from_millis(100);
        assert!(take_turn(&mut rung, start, gap));
        assert!(!take_turn(
            &mut rung,
            start + Duration::from_millis(99),
            gap
        ));
        assert!(take_turn(&mut rung, start + gap, gap));
    }
}
