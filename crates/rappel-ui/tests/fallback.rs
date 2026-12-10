use std::{env, fs, path::Path, process::Command};

use rappel_text::{Bitmap, Discovery, Format, RasterKind};
use rappel_ui::{Area, FontSpec, Fonts, Glyph, Scene, TerminalView, Theme};
use rappel_vt::{ColorScheme, Snapshot, Terminal};

const SETUP: &str = "RAPPEL_TEST_FIXTURE_FONTS";
const TEST: &str = "draws_cjk_emoji_hebrew_and_arabic_from_fallback_fonts";
const ROW: &str =
    "rappel \u{4e2d}\u{6587} \u{304b}\u{306a} \u{d55c}\u{ae00} \u{1f600}\u{2764}\u{fe0f}";
const HEBREW: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} (123) \u{5e2}\u{5d5}\u{5dc}\u{5dd}";
const ARABIC: &str = "\u{633}\u{644}\u{627}\u{645}";
const COLUMNS: u16 = 26;

// Exercises the fonts that fill in for the characters that the font of the
// terminal lacks, as the band draws them.
// Simulates fontconfig set up with the fixture fonts alone, in a process of
// its own, since fontconfig reads its setup once: Adwaita Mono for the
// terminal, the subset of Noto Sans CJK, the only font with CJK characters,
// the subsets of Noto Sans Hebrew and Noto Sans Arabic, the only ones with
// Hebrew and Arabic letters, and the bitmap subset of Noto Color Emoji for
// the font family `emoji`, as the desktop's rules give it. A row of ASCII,
// Chinese, Japanese kana, Korean and emoji, a row of two Hebrew words
// around a number in brackets, which shows from right to left, and a row
// of the Arabic word salaam, whose seen, lam and alef join and whose lam
// and alef keep a cell each, are drawn at scales 1 and 2, and compared
// with stored images.
#[test]
fn draws_cjk_emoji_hebrew_and_arabic_from_fallback_fonts() {
    if env::var(SETUP).is_ok() {
        check();
        return;
    }
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rappel-text/fixtures/fonts");
    // Write the setup: the fixture fonts but the COLR subsets, which share
    // the family of Noto Color Emoji, a cache of its own, and the font
    // family `emoji` with the binding of fontconfig's 60-generic.conf,
    // without which Adwaita Mono, which has a heart, wins the match.
    let dir = env::temp_dir().join(format!("rappel-fallback-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let setup = format!(
        "<?xml version=\"1.0\"?>\n<fontconfig>\n<dir>{}</dir>\n<cachedir>{}</cachedir>\n\
         <selectfont><rejectfont><glob>*/Noto-COLRv*</glob></rejectfont></selectfont>\n\
         <alias binding=\"same\"><family>emoji</family><prefer><family>Noto Color Emoji</family></prefer></alias>\n\
         </fontconfig>\n",
        fonts.display(),
        dir.join("cache").display()
    );
    fs::write(dir.join("fonts.conf"), setup).unwrap();
    // Run the check in a process that reads that setup.
    let status = Command::new(env::current_exe().unwrap())
        .args([TEST, "--exact", "--test-threads=1", "--nocapture"])
        .env(SETUP, "1")
        .env("FONTCONFIG_FILE", dir.join("fonts.conf"))
        .status()
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(status.success(), "the check of {TEST} failed");
}

fn check() {
    if Discovery::new().is_err() {
        eprintln!("skipped: fontconfig is not available");
        return;
    }
    let spec = FontSpec::new("Adwaita Mono", 13.0);
    let mut fonts = Fonts::new(&spec, RasterKind::Skrifa).unwrap();
    // Print the rows with the cursor hidden, so that only the text shows,
    // and order them for the screen as the binary does.
    let mut term = Terminal::new(COLUMNS, 3);
    term.advance(b"\x1b[?25l");
    term.advance(format!("{ROW}\r\n{HEBREW}\r\n{ARABIC}").as_bytes());
    let mut snapshot = Snapshot::default();
    term.snapshot(&mut snapshot);
    snapshot.reorder();
    for scale in [1.0, 2.0] {
        // Lay the rows out as the band does, in a place that they fill.
        let cell = fonts.cell(scale).unwrap();
        let size = (cell.width * u32::from(COLUMNS), cell.height * 3);
        let place = Area {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        };
        let mut view = TerminalView::new(Theme::gnome(ColorScheme::Dark, None, false));
        let scene = view
            .scene(&snapshot, &mut fonts, scale, size, place)
            .unwrap();
        // The two emoji come in color from the font for emoji.
        let colored = (scene.terminals[0].rows.iter())
            .flat_map(|row| row.glyphs)
            .filter(|glyph| glyph.bitmap.format == Format::Color)
            .count();
        assert_eq!(colored, 2);
        // Compare the rows with the stored image.
        let name = format!("fallback-adwaita-mono-13-x{}.ppm", scale * 100.0);
        check_image(&name, &paint(&scene));
    }
}

struct Image {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl Image {
    fn encode(&self) -> Vec<u8> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.extend_from_slice(&self.data);
        out
    }
}

fn paint(scene: &Scene) -> Image {
    let (width, height) = (scene.width as usize, scene.height as usize);
    let background = scene.background;
    let mut image = Image {
        width,
        height,
        data: [background.r, background.g, background.b].repeat(width * height),
    };
    for row in &scene.terminals[0].rows {
        assert!(row.backgrounds.is_empty() && row.decorations.is_empty());
        for glyph in row.glyphs {
            blend(&mut image, glyph, row.y);
        }
    }
    image
}

fn blend(image: &mut Image, glyph: &Glyph, top: i32) {
    let Bitmap {
        format,
        width,
        height,
        ref data,
        ..
    } = *glyph.bitmap;
    let color = [glyph.color.r, glyph.color.g, glyph.color.b];
    let alpha = u32::from(glyph.color.a);
    let channels = format.bytes_per_pixel();
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let (dx, dy) = (glyph.x + x, top + glyph.y + y);
            if dx < 0 || dy < 0 || dx as usize >= image.width || dy as usize >= image.height {
                continue;
            }
            let src = (y as usize * width as usize + x as usize) * channels;
            let dst = (dy as usize * image.width + dx as usize) * 3;
            let pixel = &data[src..src + channels];
            for c in 0..3 {
                let under = u32::from(image.data[dst + c]);
                image.data[dst + c] = match format {
                    // Coverage, of the whole pixel or of each channel,
                    // mixes the color of the text over what lies below.
                    Format::Gray | Format::Lcd => {
                        let cover = u32::from(pixel[c.min(channels - 1)]) * alpha / 255;
                        (u32::from(color[c]) * cover + under * (255 - cover) + 127) / 255
                    }
                    // Premultiplied color lies over what its alpha leaves.
                    Format::Color => {
                        let over = u32::from(pixel[3]);
                        u32::from(pixel[c]) + (under * (255 - over) + 127) / 255
                    }
                } as u8;
            }
        }
    }
}

fn check_image(name: &str, image: &Image) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(name);
    let encoded = image.encode();
    if env::var_os("RAPPEL_BLESS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &encoded).unwrap();
        return;
    }
    let expected = fs::read(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing; run with RAPPEL_BLESS=1 to write it",
            path.display()
        )
    });
    assert!(
        expected == encoded,
        "{} differs; check the image and run with RAPPEL_BLESS=1 to accept it",
        path.display()
    );
}
