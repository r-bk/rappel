use std::{ops::RangeInclusive, time::Duration};

use rappel_config::Group;

const CARDS: &[(&str, Card)] = &[
    ("cpu", Card::Cpu),
    ("memory", Card::Memory),
    ("network", Card::Network),
    ("disk", Card::Disk),
    ("top", Card::Top),
    ("claude-usage", Card::ClaudeUsage),
    ("claude-sessions", Card::ClaudeSessions),
];
const DEFAULT_CARDS: [Card; 5] = [
    Card::Cpu,
    Card::Memory,
    Card::Network,
    Card::Disk,
    Card::Top,
];
const INTERVAL: RangeInclusive<f64> = 0.25..=60.0;
const HISTORY: RangeInclusive<i64> = 10..=600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Cpu,
    Memory,
    Network,
    Disk,
    Top,
    ClaudeUsage,
    ClaudeSessions,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub cards: Vec<Card>,
    pub per_core: bool,
    pub interval: Duration,
    pub history: usize,
    pub sample_while_hidden: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            cards: DEFAULT_CARDS.to_vec(),
            per_core: false,
            interval: Duration::from_secs(1),
            history: 60,
            sample_while_hidden: false,
        }
    }
}

impl Options {
    pub fn read(root: &Group<'_>) -> Options {
        let group = root.group("system-monitor");
        let flag = |key: &str| group.setting(key).and_then(|value| value.boolean());
        let defaults = Options::default();
        Options {
            cards: cards(&group).unwrap_or(defaults.cards),
            per_core: flag("per-core").unwrap_or(defaults.per_core),
            interval: group
                .setting("interval")
                .and_then(|value| value.number(INTERVAL))
                .map_or(defaults.interval, Duration::from_secs_f64),
            history: group
                .setting("history")
                .and_then(|value| value.integer(HISTORY))
                .map_or(defaults.history, |history| history as usize),
            sample_while_hidden: flag("sample-while-hidden")
                .unwrap_or(defaults.sample_while_hidden),
        }
    }

    pub fn shows(&self, card: Card) -> bool {
        self.cards.contains(&card)
    }
}

fn cards(group: &Group<'_>) -> Option<Vec<Card>> {
    let nodes = group.nodes("cards");
    let (last, earlier) = nodes.split_last()?;
    for node in earlier {
        let kept = last.place();
        node.report(format!(
            "cards is set again at {kept}, so this value is ignored"
        ));
    }
    let mut cards = Vec::new();
    let mut rejected = false;
    for value in last.values() {
        let Some(card) = value.choice(CARDS) else {
            rejected = true;
            continue;
        };
        if cards.contains(&card) {
            let place = value.place();
            last.report(format!(
                "cards names a card again at {place}, which is ignored"
            ));
        } else {
            cards.push(card);
        }
    }
    if cards.is_empty() {
        if !rejected {
            last.report(
                "cards takes one or more of cpu, memory, network, disk, top, claude-usage or \
                 claude-sessions",
            );
        }
        return None;
    }
    Some(cards)
}

#[cfg(test)]
mod tests {
    use rappel_config::Config;

    use super::*;

    fn read(text: &str) -> (Options, Vec<String>) {
        let config = Config::parse(text.as_bytes());
        let options = Options::read(&config.root());
        let problems = config.problems().iter().map(ToString::to_string).collect();
        (options, problems)
    }

    // Exercises the options of a file without the group.
    // Simulates a user who never set the system monitor.
    #[test]
    fn reads_the_defaults_from_an_empty_file() {
        // Every card shows, the top card last, once a second, over a
        // minute.
        let (options, problems) = read("");
        assert_eq!(options, Options::default());
        assert!(problems.is_empty());
        assert_eq!(
            options.cards,
            [
                Card::Cpu,
                Card::Memory,
                Card::Network,
                Card::Disk,
                Card::Top
            ]
        );
        assert_eq!(options.interval, Duration::from_secs(1));
        assert_eq!(options.history, 60);
    }

    // Exercises every setting of the group.
    // Simulates a user who wants three cards in their own order, the
    // top card among them, the cores, a faster sample over a longer
    // history, and samples while hidden, given as child nodes and the
    // scalars as properties too.
    #[test]
    fn reads_every_setting_in_either_form() {
        // Write the group as child nodes.
        let nested = "system-monitor {
            cards \"disk\" \"top\" \"cpu\"
            per-core #true
            interval 0.5
            history 120
            sample-while-hidden #true
        }";
        let wanted = Options {
            cards: vec![Card::Disk, Card::Top, Card::Cpu],
            per_core: true,
            interval: Duration::from_millis(500),
            history: 120,
            sample_while_hidden: true,
        };
        assert_eq!(read(nested), (wanted.clone(), vec![]));
        // Write the scalars as properties, with the list as a child node.
        let flat = "system-monitor per-core=#true interval=0.5 history=120 \\
            sample-while-hidden=#true {
            cards \"disk\" \"top\" \"cpu\"
        }";
        assert_eq!(read(flat), (wanted, vec![]));
    }

    // Exercises the cards of Claude Code, which only a list that names
    // them shows.
    // Simulates a user who adds them after the CPU card, and one who
    // keeps the defaults.
    #[test]
    fn shows_the_claude_code_cards_only_when_named() {
        let (options, problems) =
            read("system-monitor { cards \"cpu\" \"claude-usage\" \"claude-sessions\"; }");
        assert_eq!(
            options.cards,
            [Card::Cpu, Card::ClaudeUsage, Card::ClaudeSessions]
        );
        assert!(problems.is_empty(), "{problems:?}");
        let defaults = Options::default();
        assert!(!defaults.shows(Card::ClaudeUsage) && !defaults.shows(Card::ClaudeSessions));
    }

    // Exercises lists of cards that are not plain.
    // Simulates a card named twice, a misspelled one, a list given
    // twice, a list with nothing in it, and one with no valid name.
    #[test]
    fn reports_lists_of_cards_that_are_not_plain() {
        // A second mention keeps the first place and is reported.
        let (options, problems) = read("system-monitor { cards \"cpu\" \"disk\" \"cpu\"; }");
        assert_eq!(options.cards, [Card::Cpu, Card::Disk]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("names a card again"), "{problems:?}");
        // A misspelled name is reported and left out.
        let (options, problems) = read("system-monitor { cards \"cpu\" \"gpu\"; }");
        assert_eq!(options.cards, [Card::Cpu]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("top, claude-usage or claude-sessions"),
            "{problems:?}"
        );
        // A list given twice keeps the later one.
        let (options, problems) = read("system-monitor { cards \"cpu\"; cards \"memory\"; }");
        assert_eq!(options.cards, [Card::Memory]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("set again"), "{problems:?}");
        // An empty list keeps the default.
        let (options, problems) = read("system-monitor { cards; }");
        assert_eq!(options.cards, Options::default().cards);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("one or more"), "{problems:?}");
        // A list of misspelled names keeps the default, and each name is
        // reported once.
        let (options, problems) = read("system-monitor { cards \"gpu\" \"fan\"; }");
        assert_eq!(options.cards, Options::default().cards);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(
            problems
                .iter()
                .all(|problem| !problem.contains("one or more")),
            "{problems:?}"
        );
    }

    // Exercises values outside the ranges of the settings.
    // Simulates an interval and a history too small and too large.
    #[test]
    fn keeps_the_defaults_for_values_out_of_range() {
        // Each value out of range keeps its default and is reported.
        for text in [
            "system-monitor interval=0.1",
            "system-monitor interval=61",
            "system-monitor history=9",
            "system-monitor history=601",
        ] {
            let (options, problems) = read(text);
            assert_eq!(options, Options::default(), "{text}");
            assert_eq!(problems.len(), 1, "{text}: {problems:?}");
        }
        // The ends of the ranges are accepted.
        let (options, problems) = read("system-monitor interval=0.25 history=600");
        assert_eq!(options.interval, Duration::from_millis(250));
        assert_eq!(options.history, 600);
        assert!(problems.is_empty(), "{problems:?}");
    }
}
