use std::path::{Path, PathBuf};

use rappel_config::{Config, Group, Node, Place, Problem, errors::kind::*};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

const EDGES: &[(&str, Edge)] = &[("top", Edge::Top), ("bottom", Edge::Bottom)];

const ALIGNS: &[(&str, Align)] = &[
    ("left", Align::Left),
    ("center", Align::Center),
    ("right", Align::Right),
];

#[derive(Debug, PartialEq)]
struct Settings<'a> {
    edge: Option<Edge>,
    monitor: Option<&'a str>,
    width: Option<f64>,
    height: Option<f64>,
    align: Option<Align>,
    gap: Option<i64>,
    opacity: Option<f64>,
    hide_on_focus_loss: Option<bool>,
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn load(name: &str) -> Config {
    Config::load(&fixture(name)).unwrap().unwrap()
}

fn read(config: &Config) -> Settings<'_> {
    let root = config.root();
    let placement = root.group("placement");
    Settings {
        edge: placement.setting("edge").and_then(|v| v.choice(EDGES)),
        monitor: placement.setting("monitor").and_then(|v| v.string()),
        width: placement
            .setting("width")
            .and_then(|v| v.percent(1.0..=100.0)),
        height: placement
            .setting("height")
            .and_then(|v| v.percent(1.0..=100.0)),
        align: placement.setting("align").and_then(|v| v.choice(ALIGNS)),
        gap: placement.setting("gap").and_then(|v| v.integer(0..=1000)),
        opacity: root.setting("opacity").and_then(|v| v.number(0.0..=1.0)),
        hide_on_focus_loss: root.setting("hide-on-focus-loss").and_then(|v| v.boolean()),
    }
}

fn messages(config: &Config) -> Vec<String> {
    config.problems().iter().map(Problem::to_string).collect()
}

fn unset() -> Settings<'static> {
    Settings {
        edge: None,
        monitor: None,
        width: None,
        height: None,
        align: None,
        gap: None,
        opacity: None,
        hide_on_focus_loss: None,
    }
}

// Exercises settings given as properties on the line of their group, and as
// top-level nodes.
// Simulates a short file that changes a few settings of the placement.
#[test]
fn reads_settings_from_properties() {
    // Load the file and read every setting.
    let config = load("properties.kdl");
    let settings = read(&config);
    // Check that the file parsed, each value, and that nothing was reported.
    assert!(config.parsed());
    assert_eq!(
        settings,
        Settings {
            edge: Some(Edge::Bottom),
            monitor: Some("DP-1"),
            width: Some(62.5),
            height: None,
            align: Some(Align::Right),
            gap: Some(8),
            opacity: Some(0.9),
            hide_on_focus_loss: Some(true),
        }
    );
    assert_eq!(messages(&config), Vec::<String>::new());
}

// Exercises settings given as child nodes of their group.
// Simulates the nested form with a comment, as `rappel config defaults`
// prints it.
#[test]
fn reads_settings_from_child_nodes() {
    // Load the nested file and the one with properties.
    let nested = load("children.kdl");
    let flat = load("properties.kdl");
    // Check that both forms give the same values, without problems.
    assert_eq!(read(&nested), read(&flat));
    assert_eq!(messages(&nested), Vec::<String>::new());
}

// Exercises a group given in both forms and twice, and a setting given
// twice.
// Simulates a file edited over time, where a later line changes an earlier
// one.
#[test]
fn keeps_the_later_of_two_values() {
    // Load the file and read every setting.
    let config = load("both.kdl");
    let settings = read(&config);
    // The child node beats the property before it, settings come from both
    // placement nodes, and the second opacity, a whole number, wins.
    assert_eq!(settings.width, Some(60.0));
    assert_eq!(settings.height, Some(40.0));
    assert_eq!(settings.edge, Some(Edge::Bottom));
    assert_eq!(settings.opacity, Some(1.0));
    // Each value that lost names the place of the one that won.
    assert_eq!(
        messages(&config),
        [
            "1:11: width is set again at 3:5, so this value is ignored",
            "6:1: opacity is set again at 7:1, so this value is ignored",
        ]
    );
}

// Exercises the problems of values that are wrong for their setting.
// Simulates typos and values out of range, which leave their defaults.
#[test]
fn reports_wrong_values_with_their_places() {
    // Load the file, read every setting and the two of the font group.
    let config = load("wrong.kdl");
    assert_eq!(read(&config), unset());
    let font = config.root().group("font");
    assert_eq!(font.setting("size").and_then(|v| v.integer(1..=100)), None);
    assert_eq!(font.setting("family").and_then(|v| v.string()), None);
    // Check that every wrong value is reported at its place.
    assert_eq!(
        messages(&config),
        [
            "1:11: placement takes settings, not a value",
            "1:17: edge takes top or bottom",
            "1:29: width takes a percentage from 1% to 100%, such as \"80%\"",
            "1:40: height takes a percentage from 1% to 100%, such as \"80%\"",
            "1:54: align takes left, center or right",
            "2:9: gap takes a whole number from 0 to 1000",
            "3:13: monitor takes a string",
            "5:9: opacity takes a number from 0 to 1",
            "6:20: hide-on-focus-loss takes #true or #false",
            "8:10: size takes a whole number from 1 to 100",
            "9:5: family takes one value",
        ]
    );
}

// Exercises reading a setting more than once.
// Simulates two crates that read the same group, which must not report a
// problem twice.
#[test]
fn reports_each_problem_once() {
    // Read the settings of the wrong file twice.
    let config = load("wrong.kdl");
    read(&config);
    let first = config.problems();
    read(&config);
    // Check that the second read added no problem.
    assert_eq!(config.problems(), first);
}

// Exercises the message of a name outside a set of one name or of none.
// Simulates a setting that a crate restricts to one name, and a caller that
// passes no names.
#[test]
fn names_the_choices_of_a_wrong_name() {
    // Read the wrong edge of the file with one choice and with none.
    let config = load("wrong.kdl");
    let edge = config.root().group("placement").setting("edge").unwrap();
    assert_eq!(edge.choice(&[("top", Edge::Top)]), None);
    assert_eq!(edge.choice::<Edge>(&[]), None);
    // Check that each message names the choices it had.
    let messages = messages(&config);
    assert!(messages.contains(&"1:17: edge takes top".to_string()));
    assert!(messages.contains(&"1:17: edge takes nothing".to_string()));
}

// Exercises a setting that takes a boolean or a name: either reads as
// its choice, and anything else is reported with all of them.
// Simulates a setting that is on, off or follows the desktop, given each,
// a name it lacks and a number.
#[test]
fn reads_a_boolean_or_a_name() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Mode {
        Auto,
        On,
        Off,
    }
    // Read five settings, each as a boolean or the name auto.
    let config = Config::parse(b"a #true\nb #false\nc \"auto\"\nd \"on\"\ne 1\n");
    let root = config.root();
    let mode = |key| {
        root.setting(key).and_then(|value| {
            value.choice_or_boolean(&[("auto", Mode::Auto)], |on| match on {
                true => Mode::On,
                false => Mode::Off,
            })
        })
    };
    // The booleans and the name read as their choices.
    assert_eq!(mode("a"), Some(Mode::On));
    assert_eq!(mode("b"), Some(Mode::Off));
    assert_eq!(mode("c"), Some(Mode::Auto));
    // Another name and a number are reported with every choice.
    assert_eq!(mode("d"), None);
    assert_eq!(mode("e"), None);
    let messages = messages(&config);
    assert!(messages.contains(&"4:3: d takes #true, #false or auto".to_string()));
    assert!(messages.contains(&"5:3: e takes #true, #false or auto".to_string()));
}

// Exercises a number that #false can turn off.
// Simulates a setting given as a number in its range, as #false, as a
// number out of its range, as #true and as a string.
#[test]
fn reads_a_number_or_false() {
    // Read five settings, each as a number from 1 to 10 or #false.
    let config = Config::parse(b"a 2.5\nb #false\nc 11\nd #true\ne \"5\"\n");
    let root = config.root();
    let limit = |key| {
        root.setting(key)
            .and_then(|value| value.number_or_false(1.0..=10.0))
    };
    // The number reads as itself, and #false as no number.
    assert_eq!(limit("a"), Some(Some(2.5)));
    assert_eq!(limit("b"), Some(None));
    // A number out of the range, #true and a string are reported.
    assert_eq!(limit("c"), None);
    assert_eq!(limit("d"), None);
    assert_eq!(limit("e"), None);
    let messages = messages(&config);
    for (line, key) in [(3, "c"), (4, "d"), (5, "e")] {
        let message = format!("{line}:3: {key} takes a number from 1 to 10, or #false");
        assert!(messages.contains(&message), "{messages:?}");
    }
}

// Exercises a value that the caller parses.
// Simulates a setting whose strings only its crate can check, given a
// string that the crate accepts, one that it refuses, and a number.
#[test]
fn reports_values_that_the_caller_refuses() {
    // Parse three settings and read each as a string of digits.
    let config = Config::parse(b"good \"12\"\nbad \"1x\"\nnumber 12\n");
    let root = config.root();
    let digits = |key| {
        root.setting(key)
            .and_then(|value| value.parsed("digits", |text| text.parse::<u8>().ok()))
    };
    // Check that only the string that the caller accepts is read.
    assert_eq!(digits("good"), Some(12));
    assert_eq!(digits("bad"), None);
    assert_eq!(digits("number"), None);
    // Check that each refused value is reported at its place, with what the
    // caller wanted.
    assert_eq!(
        messages(&config),
        ["2:5: bad takes digits", "3:8: number takes digits"]
    );
}

// Exercises a problem that the caller finds in a value of the right kind.
// Simulates two settings that must rise in order, given as properties on
// the line of their group, where the second is not above the first.
#[test]
fn reports_a_problem_at_the_place_of_a_value() {
    // Read both settings, then report the second at its place.
    let config = Config::parse(b"levels low=70 high=60\n");
    let group = config.root().group("levels");
    let low = group.setting("low").unwrap();
    let high = group.setting("high").unwrap();
    assert_eq!(low.integer(1..=100), Some(70));
    assert_eq!(high.integer(1..=100), Some(60));
    high.report("high takes a value above low");
    // Check that the problem points at the setting and not at its group.
    assert_eq!(messages(&config), ["1:15: high takes a value above low"]);
}

// Exercises names that no reader asks for.
// Simulates misspelled settings at the top level, as a property and as a
// child node of a group, and a group that rappel does not have, beside
// settings spelled right.
#[test]
fn reports_names_that_no_reader_asks_for() {
    // Load the file and read every setting.
    let config = load("unknown.kdl");
    let settings = read(&config);
    // Check that the settings spelled right are read.
    assert_eq!(settings.edge, Some(Edge::Bottom));
    assert_eq!(settings.opacity, Some(0.9));
    // Check that each misspelled name is reported at its place, and the
    // unknown group alone, without the names inside it.
    assert_eq!(
        messages(&config),
        [
            "1:1: opactiy is not a setting",
            "2:11: heigth is not a setting of placement",
            "3:5: widht is not a setting of placement",
            "6:1: theme is not a setting",
        ]
    );
    // Parse a group inside a group with a misspelled setting, and read the
    // font's fallback.
    let config = Config::parse(b"font {\n    fallback {\n        colour 1\n    }\n}\n");
    let fallback = config.root().group("font").group("fallback");
    assert!(fallback.setting("size").is_none());
    // Check that the name is reported with the group that holds it.
    assert_eq!(
        messages(&config),
        ["3:9: colour is not a setting of fallback"]
    );
}

// Exercises a group inside a group, given twice, and a setting with an empty
// block of children.
// Simulates the settings of a font's fallback, in the nested form.
#[test]
fn reads_a_group_inside_a_group() {
    // Load the file and read the font group and the fallback group in it.
    let config = load("nested.kdl");
    let font = config.root().group("font");
    let fallback = font.group("fallback");
    // Check that the empty block leaves the size a setting, and that the
    // fallback takes its settings from both of its nodes.
    assert_eq!(
        font.setting("size").and_then(|v| v.integer(1..=100)),
        Some(11)
    );
    assert_eq!(
        fallback.setting("family").and_then(|v| v.string()),
        Some("Noto Sans Mono")
    );
    assert_eq!(
        fallback.setting("size").and_then(|v| v.integer(1..=100)),
        Some(10)
    );
    assert_eq!(messages(&config), Vec::<String>::new());
}

// Exercises the groups that the user names in the argument of their node.
// Simulates a list of named sets of settings, where one set has a name
// with every kind of character that a name takes, one is given twice, in
// both forms and in two lists, one has a name without quotes and no
// settings, one comes without a name, one with two names, one with a number
// for a name, and one holds a misspelled setting, as the list itself does.
// The last ones have an empty name, and names with a space, a line break,
// an escape sequence and a letter that is not ASCII.
#[test]
fn reads_the_groups_that_the_user_names() {
    // Load the file and read the size of every set.
    let config = load("named.kdl");
    let sets = config.root().group("sets").named_groups("set");
    let sizes: Vec<(&str, Option<i64>)> = sets
        .iter()
        .map(|(name, set)| {
            let size = set.setting("size").and_then(|v| v.integer(1..=100));
            (*name, size)
        })
        .collect();
    // Check that each name comes once, and that the later of the two sets
    // of one name is kept.
    assert_eq!(
        sizes,
        [
            ("My_set-1", Some(11)),
            ("empty", None),
            ("wrong", None),
            ("twice", Some(13)),
        ]
    );
    // Check that the set that lost and the ones without one right name are
    // reported without what is in them, and the misspelled settings at
    // their places.
    let wanted = "set takes one name of ASCII letters, digits, - and _, as in set \"name\"";
    assert_eq!(
        messages(&config),
        [
            "3:5: set \"twice\" is set again at 18:5, so this set is ignored".to_owned(),
            format!("7:5: {wanted}"),
            format!("8:5: {wanted}"),
            format!("11:5: {wanted}"),
            "13:9: siez is not a setting of set".to_owned(),
            "15:5: size is not a setting of sets".to_owned(),
            format!("19:5: {wanted}"),
            format!("20:5: {wanted}"),
            format!("21:5: {wanted}"),
            format!("22:5: {wanted}"),
            format!("23:5: {wanted}"),
        ]
    );
    // Check that a group that the file lacks holds no groups.
    assert!(config.root().group("absent").named_groups("set").is_empty());
}

// Exercises a file that does not parse.
// Simulates syntax errors, which leave every setting at its default.
#[test]
fn reports_syntax_errors_with_their_places() {
    // Load the file, whose last lines hold an invalid number and an unknown
    // keyword.
    let config = load("broken.kdl");
    // Check that the file counts as not parsed, and that even the valid
    // setting before the errors is not read.
    assert!(!config.parsed());
    assert_eq!(read(&config), unset());
    // Check that each error names its place.
    let problems = config.problems();
    let places: Vec<Place> = problems.iter().map(|problem| problem.place).collect();
    assert_eq!(
        places,
        [
            Place { line: 4, column: 9 },
            Place {
                line: 5,
                column: 20
            }
        ]
    );
    // Check that the help that kdl gives for the keyword follows its
    // message.
    let keyword = &problems[1].message;
    assert!(keyword.starts_with("Expected keyword. "), "{keyword}");
    assert!(keyword.contains("#true"), "{keyword}");
}

// Exercises a file that is not UTF-8.
// Simulates a file written in a legacy encoding such as Latin-1.
#[test]
fn reports_bytes_that_are_not_utf8() {
    // Parse text whose second line holds a Latin-1 byte.
    let config = Config::parse(b"opacity 1\nfamily \"\xe9\"\n");
    // Check that the file counts as not parsed, that nothing is read and
    // that the byte is named.
    assert!(!config.parsed());
    assert_eq!(read(&config), unset());
    assert_eq!(messages(&config), ["2:9: the file is not UTF-8 text"]);
}

// Exercises the place of a value after non-ASCII text and CRLF lines.
// Simulates a file saved on Windows with a font name in another script.
#[test]
fn counts_columns_in_characters_across_crlf_lines() {
    // Parse two CRLF lines; the first holds two characters of two bytes.
    let config = Config::parse("font family=\"\u{e9}\u{e9}\"\r\nopacity \"x\"\r\n".as_bytes());
    let root = config.root();
    let family = root.group("font").setting("family").unwrap();
    // Check the places of a value and of a wrong one.
    assert_eq!(family.place(), Place { line: 1, column: 6 });
    assert_eq!(
        root.setting("opacity").and_then(|v| v.number(0.0..=1.0)),
        None
    );
    assert_eq!(
        messages(&config),
        ["2:9: opacity takes a number from 0 to 1"]
    );
}

// Exercises a file that does not exist.
// Simulates a user who never wrote a config file, also one whose config
// directory is a file.
#[test]
fn loads_no_config_from_a_missing_file() {
    // Load a path that does not exist, and one below a file.
    for path in [
        fixture("missing.kdl"),
        fixture("both.kdl").join("config.kdl"),
    ] {
        // Check that the load succeeds without a config.
        assert!(Config::load(&path).unwrap().is_none());
    }
    // Check that an empty config, which a caller takes in its place,
    // counts as parsed, sets nothing and reports nothing.
    let config = Config::default();
    assert!(config.parsed());
    assert_eq!(read(&config), unset());
    assert_eq!(messages(&config), Vec::<String>::new());
}

// Exercises a path that exists but cannot be read as a file.
// Simulates a directory where the config file should be.
#[test]
fn reports_a_path_that_cannot_be_read() {
    // Load the fixtures directory as a file.
    let error = Config::load(&fixture("")).err().unwrap();
    // Check that the error is the one for an unreadable file.
    assert_eq!(error.kind(), READ_FAILED);
    // Check that read gives the cause.
    let cause = Config::read(&fixture("")).err().unwrap();
    assert_eq!(cause.kind(), std::io::ErrorKind::IsADirectory);
}

// Exercises a group that the file does not hold.
// Simulates a crate that reads its settings from an empty file.
#[test]
fn reads_nothing_from_an_absent_group() {
    // Parse an empty file and read a group from it.
    let config = Config::parse(b"");
    let group: Group<'_> = config.root().group("placement");
    // Check that the empty file parsed, that the group has no setting and
    // that nothing is reported.
    assert!(config.parsed());
    assert!(group.setting("edge").is_none());
    assert_eq!(messages(&config), Vec::<String>::new());
}

// Exercises a name that a file may give one value or settings.
// Simulates a theme named once, a theme for each style, both in one file,
// and a file without a theme.
#[test]
fn tells_a_value_from_a_group() {
    // A node with one argument holds a value, which reads as a setting.
    let config = Config::parse(b"theme \"dark\"\n");
    let root = config.root();
    assert!(root.holds_value("theme"));
    assert_eq!(root.setting("theme").and_then(|v| v.string()), Some("dark"));
    assert_eq!(messages(&config), Vec::<String>::new());
    // A node with properties holds settings, which read as a group.
    let config = Config::parse(b"theme light=\"a\" dark=\"b\"\n");
    let root = config.root();
    assert!(!root.holds_value("theme"));
    let theme = root.group("theme");
    assert_eq!(theme.setting("light").and_then(|v| v.string()), Some("a"));
    assert_eq!(theme.setting("dark").and_then(|v| v.string()), Some("b"));
    assert_eq!(messages(&config), Vec::<String>::new());
    // The later node decides, and the setting reports the earlier one.
    let config = Config::parse(b"theme light=\"a\"\ntheme \"dark\"\n");
    let root = config.root();
    assert!(root.holds_value("theme"));
    assert_eq!(root.setting("theme").and_then(|v| v.string()), Some("dark"));
    assert_eq!(
        messages(&config),
        ["1:1: theme is set again at 2:1, so this value is ignored"]
    );
    // An absent name holds no value.
    let config = Config::parse(b"");
    assert!(!config.root().holds_value("theme"));
}

// Exercises nodes whose name repeats, with values and child nodes of their
// own.
// Simulates key bindings in a group given twice: two binds, one with a
// property it does not take and its action on a line of its own, a
// misspelled bind, and an unbind in the second group.
#[test]
fn reads_nodes_that_repeat() {
    // Load the file and read the binds and the unbinds of the group.
    let config = load("repeated.kdl");
    let keys = config.root().group("keys");
    let binds = keys.nodes("bind");
    let unbinds = keys.nodes("unbind");
    // Check that both binds come in the order of the file, each with its
    // key, its place and its action.
    let values = |node: &Node<'_>| -> Vec<String> {
        let values = node.values();
        values
            .iter()
            .map(|value| match node.name() {
                "switch-tab" => value.integer(0..=9).unwrap().to_string(),
                _ => value.string().unwrap().to_owned(),
            })
            .collect()
    };
    let read: Vec<(Vec<String>, Place)> = binds
        .iter()
        .map(|node| (values(node), node.place()))
        .collect();
    assert_eq!(
        read,
        [
            (vec!["Ctrl+T".to_owned()], Place { line: 2, column: 5 }),
            (vec!["Alt+3".to_owned()], Place { line: 3, column: 5 }),
        ]
    );
    let actions: Vec<(&str, Vec<String>)> = binds
        .iter()
        .flat_map(|node| node.children())
        .map(|action| (action.name(), values(&action)))
        .collect();
    assert_eq!(
        actions,
        [("new-tab", vec![]), ("switch-tab", vec!["3".to_owned()])]
    );
    // Check that the unbind of the second group is read too.
    assert_eq!(unbinds.len(), 1);
    assert_eq!(values(&unbinds[0]), ["all"]);
    // Report a problem at the first bind.
    binds[0].report("Ctrl+T is bound again");
    // Check that the problem is at its place, that the property is not a
    // setting of bind, and that the misspelled bind, which no reader asked
    // for, is reported too.
    assert_eq!(
        messages(&config),
        [
            "2:5: Ctrl+T is bound again",
            "3:18: key is not a setting of bind",
            "6:5: bnid is not a setting of keys",
        ]
    );
}
