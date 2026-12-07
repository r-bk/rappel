use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const RAPPEL: &str = env!("CARGO_BIN_EXE_rappel");

fn tput(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("tput")
        .env("TERMINFO", dir)
        .args(["-T", "xterm-rappel"])
        .args(args)
        .output()
        .unwrap();
    output.status.success().then_some(output.stdout)
}

// Exercises rappel's terminfo entry as rappel terminfo prints it.
// Simulates its installation with tic, which reads it from a pipe, and
// programs that read capabilities of it through ncurses, as tput does.
#[test]
fn describes_what_rappel_supports() {
    // Print the entry.
    let entry = Command::new(RAPPEL).arg("terminfo").output().unwrap();
    assert!(
        entry.status.success() && entry.stderr.is_empty(),
        "{entry:?}"
    );
    // Compile it from standard input into a directory of its own, without
    // a warning.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("terminfo");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut tic = Command::new("tic")
        .args(["-x", "-o"])
        .arg(&dir)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    tic.stdin.take().unwrap().write_all(&entry.stdout).unwrap();
    let tic = tic.wait_with_output().unwrap();
    assert!(tic.status.success() && tic.stderr.is_empty(), "{tic:?}");
    // Styled and colored underlines, overline, synchronized output and
    // true color go beyond xterm-256color.
    assert_eq!(tput(&dir, &["Smulx", "3"]), Some(b"\x1b[4:3m".to_vec()));
    assert_eq!(
        tput(&dir, &["Setulc", "16711808"]),
        Some(b"\x1b[58:2::255:0:128m".to_vec())
    );
    assert_eq!(tput(&dir, &["Smol"]), Some(b"\x1b[53m".to_vec()));
    assert_eq!(tput(&dir, &["Rmol"]), Some(b"\x1b[55m".to_vec()));
    assert_eq!(tput(&dir, &["Sync", "1"]), Some(b"\x1b[?2026h".to_vec()));
    assert_eq!(tput(&dir, &["Sync", "2"]), Some(b"\x1b[?2026l".to_vec()));
    assert_eq!(tput(&dir, &["Tc"]), Some(vec![]));
    // F3 with modifiers takes the form that rappel sends, which no cursor
    // position report can be taken for.
    assert_eq!(tput(&dir, &["kf15"]), Some(b"\x1b[13;2~".to_vec()));
    assert_eq!(tput(&dir, &["kf27"]), Some(b"\x1b[13;5~".to_vec()));
    // Backspace is DEL, as rappel sends it, where the xterm-256color of
    // upstream ncurses has BS.
    assert_eq!(tput(&dir, &["kbs"]), Some(b"\x7f".to_vec()));
    // The version is asked as xterm asks it, and the pattern of the
    // answer names rappel.
    assert_eq!(tput(&dir, &["XR"]), Some(b"\x1b[>0q".to_vec()));
    assert_eq!(
        tput(&dir, &["xr"]),
        Some(b"\x1bP>\\|rappel ([0-9]+\\.[0-9]+\\.[0-9]+)\x1b\\\\".to_vec())
    );
    // The secondary attributes are asked as xterm asks them, and the
    // pattern of the answer is rappel's.
    assert_eq!(tput(&dir, &["RV"]), Some(b"\x1b[>c".to_vec()));
    assert_eq!(tput(&dir, &["rv"]), Some(b"\x1b\\[>1;0;0c".to_vec()));
    // The title line writes the title through OSC 2, and dsl empties it.
    assert_eq!(tput(&dir, &["hs"]), Some(vec![]));
    assert_eq!(tput(&dir, &["tsl"]), Some(b"\x1b]2;".to_vec()));
    assert_eq!(tput(&dir, &["TS"]), Some(b"\x1b]2;".to_vec()));
    assert_eq!(tput(&dir, &["fsl"]), Some(b"\x07".to_vec()));
    assert_eq!(tput(&dir, &["dsl"]), Some(b"\x1b]2;\x07".to_vec()));
    // What xterm-256color declares and rappel lacks is gone: changes of
    // the colors and of the cursor color, left and right margins, the
    // printer, memory lock and the meta mode.
    for cap in [
        "ccc", "initc", "oc", "Cs", "Cr", "smglp", "smglr", "smgrp", "mgc", "mc0", "mc4", "mc5",
        "mc5i", "meml", "memu", "km", "smm", "rmm",
    ] {
        assert_eq!(tput(&dir, &[cap]), None, "{cap}");
    }
    // The rest is xterm's.
    assert_eq!(tput(&dir, &["cup", "4", "9"]), Some(b"\x1b[5;10H".to_vec()));
    assert_eq!(tput(&dir, &["colors"]), Some(b"256\n".to_vec()));
    fs::remove_dir_all(&dir).unwrap();
}

// Exercises rappel terminfo install as a user runs it.
// Simulates installs into directories that the user can write, where
// rappel runs tic without sudo: one that exists, and one that does not
// yet, such as a first ~/.terminfo, which tic makes. Simulates too a path
// whose parent is missing and a path to a file, which rappel refuses
// before it runs tic, and a PATH without tic.
#[test]
fn installs_the_entry() {
    let install = |dir: &Path| {
        Command::new(RAPPEL)
            .args(["terminfo", "install"])
            .arg(dir)
            .output()
            .unwrap()
    };
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("terminfo-install");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    // An existing directory and a new one under it take the entry without
    // a word, and ncurses finds it in both.
    let new = root.join("new");
    for dir in [&root, &new] {
        let output = install(dir);
        assert!(
            output.status.success() && output.stdout.is_empty() && output.stderr.is_empty(),
            "{output:?}"
        );
        assert_eq!(tput(dir, &["Smol"]), Some(b"\x1b[53m".to_vec()));
    }
    // A path under a missing directory, and a path to a file, fail with
    // one line that names the path and their reason, and nothing is made.
    let deeper = root.join("missing/deeper");
    let file = root.join("file");
    fs::write(&file, b"").unwrap();
    let cases = [
        (
            &deeper,
            format!("rappel: neither {deeper:?} nor its parent is a directory\n"),
        ),
        (&file, format!("rappel: {file:?} is not a directory\n")),
    ];
    for (dir, wanted) in cases {
        let output = install(dir);
        assert!(!output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), wanted);
    }
    assert!(!root.join("missing").exists());
    assert!(fs::metadata(&file).unwrap().is_file());
    // Without tic on the PATH, rappel names the program it cannot start,
    // and the error of the system, on one line.
    let output = Command::new(RAPPEL)
        .args(["terminfo", "install"])
        .arg(&root)
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("rappel: rappel cannot start tic: "),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    fs::remove_dir_all(&root).unwrap();
}
