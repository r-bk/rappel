mod common;

use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use common::{lavapipe, logs, session, start_with};
use serde_json::Value;

const RUN_TIMEOUT: Duration = Duration::from_secs(600);
const POLL: Duration = Duration::from_millis(100);
const CATEGORIES: [(&str, &str); 8] = [
    ("unicode_wide_results", "wide"),
    ("sri_results", "sri"),
    ("sfz_results", "sfz"),
    ("ri_results", "ri"),
    ("emoji_zwj_results", "zwj"),
    ("emoji_vs16_results", "vs16"),
    ("emoji_vs15_results", "vs15"),
    ("narrow_results", "narrow"),
];

fn ucs_detect() -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join("ucs-detect"))
        .find(|path| path.is_file())
}

fn line(category: &str, text: &Value, failure: &Value) -> String {
    assert!(failure.get("delta_ypos").is_none(), "{failure}");
    format!(
        "{category} {} {} {}",
        text.as_str().unwrap(),
        failure["measured_by_terminal"],
        failure["measured_by_wcwidth"]
    )
}

fn failures(report: &Value) -> BTreeSet<String> {
    let results = &report["test_results"];
    let mut lines = BTreeSet::new();
    for (key, category) in CATEGORIES {
        let versions = results[key]
            .as_object()
            .into_iter()
            .flat_map(|v| v.values());
        for version in versions {
            for failure in version["failed_codepoints"].as_array().unwrap() {
                lines.insert(line(category, &failure["wchar"], failure));
            }
        }
    }
    let languages = results["language_results"]
        .as_object()
        .into_iter()
        .flat_map(|l| l.values());
    for language in languages {
        for failure in language["failed"].as_array().unwrap() {
            if failure.get("inherited_from").is_none() {
                lines.insert(line("lang", &failure["wchars"], failure));
            }
        }
    }
    lines
}

// Exercises the widths that rappel gives the characters that terminals
// disagree on, as ucs-detect measures them with cursor position reports,
// against the failures that the M7 plan records.
// Simulates a developer who runs ucs-detect with its defaults in the band;
// skipped when ucs-detect is not on the PATH.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn ucs_detect_finds_only_the_recorded_failures() {
    let Some(ucs_detect) = ucs_detect() else {
        eprintln!("skipped: ucs-detect is not on the PATH");
        return;
    };
    logs();
    let mut session = session(1);
    // Start ucs-detect as the shell of the band.
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let report = session.dir().join("ucs-detect.json");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", fixtures.join("ucs-detect.sh").into_os_string()),
        ("UCS_DETECT", ucs_detect.into_os_string()),
        ("UCS_REPORT", report.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // Wait until it saved its report and exited without an error.
    let status = report.with_extension("json.status");
    let deadline = Instant::now() + RUN_TIMEOUT;
    while !status.exists() {
        assert!(!rappel.has_exited(), "rappel exited");
        assert!(Instant::now() < deadline, "ucs-detect did not finish");
        thread::sleep(POLL);
    }
    let code = fs::read_to_string(&status).unwrap();
    assert_eq!(code.trim(), "0", "ucs-detect failed, see the band");
    // It is the version that the fixture was recorded with, since each
    // version brings its own tables.
    let report: Value = serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!(
        report["ucs_detect_version"], "2.3.13",
        "the failures are recorded for ucs-detect 2.3.13"
    );
    // Write the failures it found next to the report, in the form of the
    // fixture.
    let found = failures(&report);
    let list = session.dir().join("ucs-detect.txt");
    let text: String = found.iter().map(|line| format!("{line}\n")).collect();
    fs::write(&list, text).unwrap();
    // It found each recorded failure and no other.
    let recorded = fs::read_to_string(fixtures.join("ucs-detect.txt")).unwrap();
    let recorded: BTreeSet<String> = recorded.lines().map(str::to_owned).collect();
    let new: Vec<&String> = found.difference(&recorded).collect();
    let passing: Vec<&String> = recorded.difference(&found).collect();
    assert!(
        new.is_empty() && passing.is_empty(),
        "new failures: {new:#?}\nrecorded failures that pass: {passing:#?}\n\
         the failures found are in {}",
        list.display()
    );
}
