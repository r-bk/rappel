use std::process::Command;

use rappel_config::Config;

const RAPPEL: &str = env!("CARGO_BIN_EXE_rappel");

// Exercises `rappel config defaults` as a user runs it.
// Simulates a user who prints the defaults to start a config file: rappel
// prints KDL that parses without a problem, and exits with success,
// without a compositor.
#[test]
fn prints_the_defaults() {
    // Run the command without a Wayland display.
    let output = Command::new(RAPPEL)
        .args(["config", "defaults"])
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    // It succeeds, prints nothing on stderr, and prints the placement and
    // the opacity.
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("placement {\n"), "{text}");
    assert!(text.ends_with("opacity 1.0\n"), "{text}");
    // The text parses as KDL, and every node in it is a setting that the
    // file takes.
    let config = Config::parse(text.as_bytes());
    let root = config.root();
    let placement = root.group("placement");
    for key in ["edge", "monitor", "width", "height", "align", "gap"] {
        assert!(placement.setting(key).is_some(), "{key}");
    }
    assert!(root.setting("opacity").is_some());
    assert_eq!(config.problems(), vec![]);
}

// Exercises `rappel config` without its command.
// Simulates a user who leaves out defaults: rappel prints the error and the
// usage, and exits with failure.
#[test]
fn rejects_config_without_a_command() {
    // Run the command without its subcommand.
    let output = Command::new(RAPPEL).arg("config").output().unwrap();
    // It fails, names the error and prints the usage.
    assert!(!output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(
        text.contains("rappel: the command line lacks a command"),
        "{text}"
    );
    assert!(text.contains("usage: rappel"), "{text}");
}
