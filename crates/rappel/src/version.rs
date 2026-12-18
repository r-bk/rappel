use rappel_ui::AboutLine;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const COMMIT: Option<&str> = option_env!("RAPPEL_COMMIT");
const BUILT: &str = env!("RAPPEL_BUILT");
const COPYRIGHT: &str = env!("RAPPEL_COPYRIGHT");

pub fn about(title: &str) -> Vec<AboutLine> {
    lines(title, VERSION, COMMIT, BUILT, COPYRIGHT)
}

pub fn info(title: &str) -> Vec<AboutLine> {
    lines(title, VERSION, COMMIT, BUILT, "")
}

pub fn text(line: &AboutLine) -> String {
    format!(
        "{}{}",
        line.label,
        line.value.as_deref().unwrap_or_default()
    )
}

fn lines(
    title: &str,
    version: &str,
    commit: Option<&str>,
    built: &str,
    copyright: &str,
) -> Vec<AboutLine> {
    let value = |label: &str, value: &str| AboutLine {
        label: format!("{label} "),
        value: Some(value.to_owned()),
    };
    let mut lines = vec![value(title, version)];
    lines.extend(commit.map(|commit| value("commit", commit)));
    lines.push(value("built", built));
    if !copyright.is_empty() {
        lines.push(AboutLine {
            label: notice(copyright),
            value: None,
        });
    }
    lines
}

fn notice(copyright: &str) -> String {
    let rest = copyright
        .strip_prefix("Copyright")
        .map_or(copyright, str::trim_start);
    match rest.starts_with("(c)") {
        true => rest.to_owned(),
        false => format!("(c) {rest}"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    // Exercises the lines that About shows.
    // Simulates a build from a clean git tree, one from a tree with
    // changes, one from a source archive without git and without the
    // LICENSE file, and copyright lines with and without "(c)".
    #[test]
    fn describes_the_build() {
        let sha = "8da4e89a78";
        let copyright = "Copyright (c) 2026 Rafael Buchbinder";
        let texts = |lines: Vec<AboutLine>| lines.iter().map(text).collect::<Vec<_>>();
        // A clean tree gives the commit alone.
        assert_eq!(
            texts(lines("rappel", "0.1.0", Some(sha), "1763400000", copyright)),
            [
                "rappel 0.1.0".to_owned(),
                format!("commit {sha}"),
                "built 1763400000".to_owned(),
                "(c) 2026 Rafael Buchbinder".to_owned(),
            ]
        );
        // The version, the commit and the build time are values, which the
        // window copies, and the copyright line is text alone.
        let about = lines("rappel", "0.1.0", Some(sha), "1763400000", copyright);
        let values: Vec<_> = about.iter().map(|line| line.value.as_deref()).collect();
        assert_eq!(values, [Some("0.1.0"), Some(sha), Some("1763400000"), None]);
        assert_eq!(about[1].label, "commit ");
        // A tree with changes gives the commit with its flag.
        let dirty = format!("{sha}-dirty");
        let about = lines("rappel", "0.1.0", Some(&dirty), "1763400000", copyright);
        assert_eq!(about[1].value.as_deref(), Some(dirty.as_str()));
        // Without git and without a copyright line, the version and the
        // build time remain.
        assert_eq!(
            texts(lines("rappel", "0.1.0", None, "1763400000", "")),
            ["rappel 0.1.0", "built 1763400000"]
        );
        // The notice starts at "(c)", without the word Copyright, and gets
        // one when the line lacks it.
        assert_eq!(notice("Copyright 2026 A"), "(c) 2026 A");
        assert_eq!(notice("(c) 2026 A"), "(c) 2026 A");
    }

    // Exercises the values that the build script embeds, and the lines of
    // the command beside those of the window.
    // Simulates this build, whose LICENSE names the copyright holder, and
    // which, in rappel's git tree, names its commit.
    #[test]
    fn embeds_the_build_of_this_binary() {
        assert!(BUILT.parse::<u64>().is_ok(), "{BUILT}");
        assert!(COPYRIGHT.starts_with("Copyright (c) "), "{COPYRIGHT}");
        let about = about("rappel");
        assert_eq!(
            text(&about[0]),
            format!("rappel {}", env!("CARGO_PKG_VERSION"))
        );
        // In a git tree the commit is 10 hex digits, with the dirty flag
        // when the tree has changes.
        let git = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.git");
        if git.exists() {
            let commit = COMMIT.expect("a build in a git tree names its commit");
            let sha = commit.strip_suffix("-dirty").unwrap_or(commit);
            assert_eq!(sha.len(), 10, "{commit}");
            assert!(sha.bytes().all(|byte| byte.is_ascii_hexdigit()), "{commit}");
        }
        // The command prints the lines of the window without the copyright
        // notice, which ends those of the window.
        let (notice, rest) = about.split_last().unwrap();
        assert!(text(notice).starts_with("(c) "), "{notice:?}");
        assert_eq!(info("rappel"), rest);
    }
}
