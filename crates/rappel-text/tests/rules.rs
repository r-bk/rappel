use std::{env, fs, path::Path, process::Command};

use rappel_text::{Antialias, Discovery, FontQuery, HintStyle, Slant, Weight};

const RULE: &str = "RAPPEL_TEST_HINT_RULE";
const TEST: &str = "leaves_the_hint_style_to_fontconfig_rules";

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
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/fonts");
    for rule in ["none", "absent"] {
        // Write the setup: the fonts, a cache of its own, and the rule.
        let dir = env::temp_dir().join(format!("rappel-rules-{}-{rule}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let edit = match rule {
            "none" => {
                r#"<match target="pattern"><edit name="hintstyle" mode="append"><const>hintnone</const></edit></match>"#
            }
            _ => "",
        };
        let setup = format!(
            "<?xml version=\"1.0\"?>\n<fontconfig>\n<dir>{}</dir>\n<cachedir>{}</cachedir>\n{edit}\n</fontconfig>\n",
            fonts.display(),
            dir.join("cache").display()
        );
        fs::write(dir.join("fonts.conf"), setup).unwrap();
        // Run the check in a process that reads that setup.
        let status = Command::new(env::current_exe().unwrap())
            .args([TEST, "--exact", "--test-threads=1", "--nocapture"])
            .env(RULE, rule)
            .env("FONTCONFIG_FILE", dir.join("fonts.conf"))
            .status()
            .unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(status.success(), "the check with the rule {rule} failed");
    }
}

fn check(rule: &str) {
    let Ok(discovery) = Discovery::new() else {
        eprintln!("skipped: fontconfig is not available");
        return;
    };
    let query = FontQuery {
        family: "Adwaita Mono".to_owned(),
        weight: Weight::REGULAR,
        slant: Slant::Roman,
        points: 13.0,
        dpi: 96.0,
        hint_style: HintStyle::Slight,
    };
    let found = discovery.best(&query).unwrap();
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
