use std::{fs, path::Path, process::Command};

fn tput(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("tput")
        .env("TERMINFO", dir)
        .args(["-T", "xterm-rappel"])
        .args(args)
        .output()
        .unwrap();
    output.status.success().then_some(output.stdout)
}

// Exercises rappel's terminfo entry. Simulates its installation with tic
// and programs that read capabilities of it through ncurses, as tput does.
#[test]
fn describes_what_rappel_supports() {
    // Compile the entry into a directory of its own, without a warning.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("terminfo");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/xterm-rappel.terminfo");
    let tic = Command::new("tic")
        .args(["-x", "-o"])
        .arg(&dir)
        .arg(&source)
        .output()
        .unwrap();
    assert!(tic.status.success() && tic.stderr.is_empty(), "{tic:?}");
    // Styled and colored underlines, overline, synchronized output and
    // true color go beyond xterm-256color.
    assert_eq!(tput(&dir, &["Smulx", "3"]), Some(b"\x1b[4:3m".to_vec()));
    assert_eq!(
        tput(&dir, &["Setulc", "16711808"]),
        Some(b"\x1b[58:2::255:0:128m".to_vec())
    );
    assert_eq!(tput(&dir, &["Smol"]), Some(b"\x1b[53m".to_vec()));
    assert_eq!(tput(&dir, &["Sync", "1"]), Some(b"\x1b[?2026h".to_vec()));
    assert_eq!(tput(&dir, &["Sync", "2"]), Some(b"\x1b[?2026l".to_vec()));
    assert_eq!(tput(&dir, &["Tc"]), Some(vec![]));
    // F3 with modifiers takes the form that rappel sends, which no cursor
    // position report can be taken for.
    assert_eq!(tput(&dir, &["kf15"]), Some(b"\x1b[13;2~".to_vec()));
    assert_eq!(tput(&dir, &["kf27"]), Some(b"\x1b[13;5~".to_vec()));
    // What xterm-256color declares and rappel lacks is gone: changes of
    // the colors and of the cursor color, left and right margins, the
    // printer, memory lock, the meta mode and xterm's version.
    for cap in [
        "ccc", "initc", "oc", "Cs", "Cr", "smglp", "smglr", "smgrp", "mgc", "mc0", "mc4", "mc5",
        "mc5i", "meml", "memu", "km", "smm", "rmm", "XR", "xr", "RV", "rv",
    ] {
        assert_eq!(tput(&dir, &[cap]), None, "{cap}");
    }
    // The rest comes from xterm-256color.
    assert_eq!(tput(&dir, &["cup", "4", "9"]), Some(b"\x1b[5;10H".to_vec()));
    assert_eq!(tput(&dir, &["colors"]), Some(b"256\n".to_vec()));
    fs::remove_dir_all(&dir).unwrap();
}
