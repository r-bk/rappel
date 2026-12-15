use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use rappel_linux::Notice;
use rappel_vt::{BlockKind, CommandOutcome, ProgramState, ProgramStatus};

use crate::{busy::Ringer, io::Finished, tab::Owner};

const GAP: Duration = Duration::from_secs(1);
const TITLE_CHARS: usize = 256;
const BODY_CHARS: usize = 1024;

#[derive(Default)]
pub struct Notices {
    posted: HashMap<Owner, Instant>,
    waiting: HashMap<Owner, Notice>,
}

impl Notices {
    pub fn post(
        &mut self,
        owner: Owner,
        (title, body): (&str, &str),
        now: Instant,
    ) -> Option<Notice> {
        let notice = Notice {
            id: format!("{}/{}", owner.tab, owner.pane),
            title: cut(title, TITLE_CHARS),
            body: cut(body, BODY_CHARS),
        };
        match self.posted.get(&owner) {
            Some(&at) if now.duration_since(at) < GAP => {
                self.waiting.insert(owner, notice);
                None
            }
            _ => {
                self.waiting.remove(&owner);
                self.posted.insert(owner, now);
                Some(notice)
            }
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.waiting
            .keys()
            .filter_map(|owner| self.posted.get(owner))
            .map(|&at| at + GAP)
            .min()
    }

    pub fn due(&mut self, now: Instant) -> Vec<Notice> {
        let posted = &mut self.posted;
        let due: Vec<(Owner, Notice)> = self
            .waiting
            .extract_if(|owner, _| {
                posted
                    .get(owner)
                    .is_none_or(|&at| now.duration_since(at) >= GAP)
            })
            .collect();
        let waiting = &self.waiting;
        posted.retain(|owner, &mut at| now.duration_since(at) < GAP || waiting.contains_key(owner));
        due.into_iter()
            .map(|(owner, notice)| {
                posted.insert(owner, now);
                notice
            })
            .collect()
    }
}

pub fn clicked(id: &str) -> (&str, Option<u32>) {
    match id.split_once('/') {
        Some((tab, pane)) => (tab, pane.parse().ok()),
        None => (id, None),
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

pub fn status_body(status: &ProgramStatus) -> String {
    if let Some(message) = &status.message {
        return message.clone();
    }
    let app = status.app.as_deref().unwrap_or("The program");
    let what = match (status.state, status.kind) {
        (ProgramState::Blocked, Some(BlockKind::Permission)) => "asks for a permission",
        (ProgramState::Blocked, Some(BlockKind::Question)) => "asks a question",
        (ProgramState::Blocked, Some(BlockKind::Auth)) => "asks you to sign in",
        (ProgramState::Blocked, None) => "waits for you",
        (ProgramState::Done, _) => "is done",
        (ProgramState::Error, _) => "failed",
        (ProgramState::Working, _) => "works",
        (ProgramState::Idle, _) => "is idle",
    };
    format!("{app} {what}")
}

pub fn command_body(finished: Finished) -> String {
    let what = match finished.end.outcome {
        CommandOutcome::Succeeded => "succeeded",
        CommandOutcome::Failed => "failed",
        CommandOutcome::Ended => "ended",
    };
    let code = match finished.end.code {
        Some(code) if finished.end.outcome != CommandOutcome::Succeeded => {
            format!(" with exit code {code}")
        }
        _ => String::new(),
    };
    let seconds = finished.took.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let took = match (hours, minutes, seconds) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, 0) => format!("{minutes} min"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, 0, _) => format!("{hours} h"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    };
    format!("The command {what}{code} after {took}")
}

fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

#[cfg(test)]
mod tests {
    use rappel_store::TabId;
    use rappel_vt::CommandEnd;

    use super::*;

    // Exercises the pace of the notifications: a pane posts at once, then
    // at most once a second, the newest notice of the second waiting for
    // its end, while another pane of the same tab posts on its own pace;
    // the title and the body are cut at a character.
    // Simulates a program that posts three notifications in a row in one
    // pane, one in another, one more as the waiting one falls due, and one
    // with a long title and body.
    #[test]
    fn posts_at_most_once_a_second_per_pane() {
        let mut notices = Notices::default();
        let tab = TabId::new();
        let (a, b) = (Owner { tab, pane: 10 }, Owner { tab, pane: 11 });
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        // The first notice goes at once, with the ids of the tab and the
        // pane.
        let first = notices.post(a, ("t", "1"), start).unwrap();
        assert_eq!(
            (first.id, first.body),
            (format!("{tab}/10"), "1".to_owned())
        );
        assert_eq!(notices.deadline(), None);
        // Two more within the second wait, the newer replacing the older.
        assert_eq!(notices.post(a, ("t", "2"), ms(100)), None);
        assert_eq!(notices.post(a, ("t", "3"), ms(200)), None);
        assert_eq!(notices.deadline(), Some(ms(1000)));
        // Another pane posts at once all the same.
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
        // A pane that posted more than a second ago posts at once.
        assert!(notices.post(b, ("t", "6"), ms(1400)).is_some());
        // A notice that posts at once, though the one that waited was not
        // taken yet, leaves nothing waiting to replace it later.
        assert!(notices.post(a, ("t", "7"), ms(2000)).is_some());
        assert_eq!(notices.deadline(), None);
        assert!(notices.due(ms(3000)).is_empty());
        // The title and the body are cut at a character.
        let long = "\u{e9}".repeat(2000);
        let other = Owner {
            tab: TabId::new(),
            pane: 10,
        };
        let cut = notices.post(other, (&long, &long), ms(1600)).unwrap();
        assert_eq!(cut.title.chars().count(), TITLE_CHARS);
        assert_eq!(cut.body.chars().count(), BODY_CHARS);
    }

    // Exercises the tab and the pane that a click on a notification names.
    // Simulates the id of a notification of a pane, one that rappel posted
    // before its tabs had panes, and one whose pane does not read as a
    // number.
    #[test]
    fn reads_the_tab_and_the_pane_of_a_click() {
        let tab = TabId::new().to_string();
        assert_eq!(clicked(&format!("{tab}/42")), (tab.as_str(), Some(42)));
        assert_eq!(clicked(&tab), (tab.as_str(), None));
        assert_eq!(clicked(&format!("{tab}/x")), (tab.as_str(), None));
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

    // Exercises the body of the notification of a status: the message of
    // the program, or else a sentence for the state and the kind that names
    // the app, or the program when it names none.
    // Simulates Claude Code that asks for a permission, a question and a
    // sign-in, waits, is done and fails with a message, and a program that
    // names no app.
    #[test]
    fn says_what_the_program_wants() {
        let status = |state, kind, app: Option<&str>| ProgramStatus {
            state,
            kind,
            progress: None,
            app: app.map(str::to_owned),
            title: None,
            message: None,
        };
        let app = Some("claude-code");
        let body = |state, kind| status_body(&status(state, kind, app));
        // Each kind of wait says what the app wants.
        let blocked = ProgramState::Blocked;
        assert_eq!(
            body(blocked, Some(BlockKind::Permission)),
            "claude-code asks for a permission"
        );
        assert_eq!(
            body(blocked, Some(BlockKind::Question)),
            "claude-code asks a question"
        );
        assert_eq!(
            body(blocked, Some(BlockKind::Auth)),
            "claude-code asks you to sign in"
        );
        assert_eq!(body(blocked, None), "claude-code waits for you");
        // The other states say what came of the app.
        assert_eq!(body(ProgramState::Done, None), "claude-code is done");
        assert_eq!(body(ProgramState::Error, None), "claude-code failed");
        assert_eq!(body(ProgramState::Working, None), "claude-code works");
        assert_eq!(body(ProgramState::Idle, None), "claude-code is idle");
        // Without an app, the sentence names the program.
        let unnamed = status(ProgramState::Done, None, None);
        assert_eq!(status_body(&unnamed), "The program is done");
        // A message takes the place of the sentence.
        let failed = ProgramStatus {
            message: Some("The tests failed".to_owned()),
            ..status(ProgramState::Error, None, app)
        };
        assert_eq!(status_body(&failed), "The tests failed");
    }

    // Exercises the body of the notification of a long command: how it
    // ended, its exit code unless it succeeded, and how long it ran, in
    // the two largest units.
    // Simulates commands that succeed, fail with and without a code, are
    // stopped by Ctrl+C, and end with no status, after times from seconds
    // to hours.
    #[test]
    fn says_how_the_command_ended_and_how_long_it_ran() {
        let body = |outcome, code, seconds: u64| {
            command_body(Finished {
                end: CommandEnd { outcome, code },
                took: Duration::from_millis(seconds * 1000 + 999),
            })
        };
        // Each outcome, with the code when it says more than the outcome.
        assert_eq!(
            body(CommandOutcome::Succeeded, Some(0), 12),
            "The command succeeded after 12 s"
        );
        assert_eq!(
            body(CommandOutcome::Failed, Some(2), 65),
            "The command failed with exit code 2 after 1 min 5 s"
        );
        assert_eq!(
            body(CommandOutcome::Failed, None, 120),
            "The command failed after 2 min"
        );
        assert_eq!(
            body(CommandOutcome::Ended, Some(130), 3600),
            "The command ended with exit code 130 after 1 h"
        );
        assert_eq!(
            body(CommandOutcome::Ended, None, 3 * 3600 + 25 * 60 + 9),
            "The command ended after 3 h 25 min"
        );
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
