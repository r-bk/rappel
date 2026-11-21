use std::{env, fs, path::Path, process::Command};

use rappel_text::{Antialias, Discovery, FontFlags, FontQuery, HintStyle, Slant, Weight};

const RULE: &str = "RAPPEL_TEST_RULE";
const HINT_TEST: &str = "leaves_the_hint_style_to_fontconfig_rules";
const LIST_TEST: &str = "reads_every_family_of_a_list";
const FLAGS_TEST: &str = "reads_the_yes_no_values_of_font_rules";
const HINT_NONE: &str = r#"<match target="pattern"><edit name="hintstyle" mode="append"><const>hintnone</const></edit></match>"#;
const FONT_FLAGS: &str = r#"<match target="font"><edit name="antialias" mode="assign"><bool>false</bool></edit><edit name="autohint" mode="assign"><bool>true</bool></edit><edit name="embeddedbitmap" mode="assign"><bool>false</bool></edit></match>"#;

// Exercises the order in which the desktop's hint style meets fontconfig's
// rules.
// Simulates fontconfig set up with the bundled Adwaita Mono alone, once
// with a rule that sets the hint style before the match, as fontconfig's
// 10-hinting-none.conf does, and once without; each runs this test again
// in a process of its own, since fontconfig reads its setup once.
#[test]
fn leaves_the_hint_style_to_fontconfig_rules() {
    if let Ok(rule) = env::var(RULE) {
        check(&rule);
        return;
    }
    run_with(HINT_TEST, "none", HINT_NONE);
    run_with(HINT_TEST, "absent", "");
}

// Exercises a list of families, as a Pango font description names one.
// Simulates fontconfig set up with the bundled Adwaita Mono alone and a
// rule that turns hinting off for a pattern that names Adwaita Mono as a
// family of its own, in a process of its own: a query for an unknown
// family and Adwaita Mono meets the rule.
#[test]
fn reads_every_family_of_a_list() {
    if env::var(RULE).is_ok() {
        check_list();
        return;
    }
    let rule = r#"<match target="pattern"><test name="family"><string>Adwaita Mono</string></test><edit name="hintstyle" mode="append"><const>hintnone</const></edit></match>"#;
    run_with(LIST_TEST, "list", rule);
}

// Exercises the yes/no values that fontconfig's rules give a font, in
// the match of a query and in the match of a fallback font settled by its
// file.
// Simulates fontconfig set up with the bundled Adwaita Mono alone and a
// rule on the font that turns antialiasing and embedded bitmaps off and
// the autohinter on, in a process of its own.
#[test]
fn reads_the_yes_no_values_of_font_rules() {
    if env::var(RULE).is_ok() {
        check_flags();
        return;
    }
    run_with(FLAGS_TEST, "flags", FONT_FLAGS);
}

fn run_with(test: &str, case: &str, edit: &str) {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/fonts");
    // Write the setup: the fonts, a cache of its own, and the rule.
    let dir = env::temp_dir().join(format!("rappel-rules-{}-{case}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let setup = format!(
        "<?xml version=\"1.0\"?>\n<fontconfig>\n<dir>{}</dir>\n<cachedir>{}</cachedir>\n{edit}\n</fontconfig>\n",
        fonts.display(),
        dir.join("cache").display()
    );
    fs::write(dir.join("fonts.conf"), setup).unwrap();
    // Run the check in a process that reads that setup.
    let status = Command::new(env::current_exe().unwrap())
        .args([test, "--exact", "--test-threads=1", "--nocapture"])
        .env(RULE, case)
        .env("FONTCONFIG_FILE", dir.join("fonts.conf"))
        .status()
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(status.success(), "the check {case} of {test} failed");
}

fn query(family: &str) -> FontQuery {
    FontQuery {
        family: family.to_owned(),
        weight: Weight::REGULAR,
        slant: Slant::Roman,
        points: 13.0,
        dpi: 96.0,
        hint_style: HintStyle::Slight,
    }
}

fn check_list() {
    let Ok(discovery) = Discovery::new() else {
        eprintln!("skipped: fontconfig is not available");
        return;
    };
    // The second family of the list reaches the rule on its own.
    let found = discovery
        .best(&query("No Such Family, Adwaita Mono"))
        .unwrap();
    assert_eq!(found.candidate.family, "Adwaita Mono");
    assert_eq!(found.hint_style, Some(HintStyle::None));
}

fn check(rule: &str) {
    let Ok(discovery) = Discovery::new() else {
        eprintln!("skipped: fontconfig is not available");
        return;
    };
    let found = discovery.best(&query("Adwaita Mono")).unwrap();
    assert_eq!(found.candidate.family, "Adwaita Mono");
    let options = found.render_options(Antialias::Gray, HintStyle::Slight, 17.0);
    match rule {
        // The rule's hint style stays, and turns hinting off.
        "none" => {
            assert_eq!(found.hint_style, Some(HintStyle::None));
            assert_eq!(options.hint_style, HintStyle::None);
        }
        // Without a rule the desktop's hint style reaches the match.
        _ => {
            assert_eq!(found.hint_style, Some(HintStyle::Slight));
            assert_eq!(options.hint_style, HintStyle::Slight);
        }
    }
}

fn check_flags() {
    let Ok(discovery) = Discovery::new() else {
        eprintln!("skipped: fontconfig is not available");
        return;
    };
    let ruled = FontFlags {
        antialias: false,
        hinting: true,
        autohint: true,
        embedded_bitmap: false,
    };
    // The match of a query carries the values of the rule.
    let found = discovery.best(&query("Adwaita Mono")).unwrap();
    assert_eq!(found.flags, ruled);
    // The font settled by its file for the bold face of another family
    // carries them too.
    let bold = FontQuery {
        weight: Weight::BOLD,
        ..query("monospace")
    };
    let settled = discovery.settle(&bold, &found.candidate).unwrap();
    assert_eq!(settled.candidate, found.candidate);
    assert_eq!(settled.flags, ruled);
    // The font goes without antialiasing whatever the desktop asks, and
    // takes the autohinter.
    let options = settled.render_options(Antialias::Gray, HintStyle::Slight, 17.0);
    assert_eq!(
        (options.antialias, options.autohint),
        (Antialias::None, true)
    );
}
