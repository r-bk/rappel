mod bench;
mod compare;
mod image;
mod sample;
mod shot;

mod errors {
    tighterror::include_errors!(errors);

    pub fn failed(kind: ErrorKind, detail: impl std::fmt::Display) -> Error {
        tracing::error!("{detail}");
        kind.into()
    }
}

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use rappel_render::Correction;
use rappel_text::{
    Antialias, Discovery, Face, FontQuery, HintStyle, RasterKind, Slant, SubpixelOrder, Weight,
};
use rappel_ui::Rgba;

use crate::{
    errors::{Error, category, failed, kind::*},
    image::Image,
    sample::Sample,
    shot::{DPI, Layout, ShotOptions},
};

const USAGE: &str = "usage:
  rappel-textlab shot --out FILE.png [--font NAME | --font-file PATH] [--size PT]
                 [--scale S] [--aa none|gray|subpixel [--rgba rgb|bgr|vrgb|vbgr]]
                 [--raster skrifa|freetype] [--layout device|gtk4]
                 [--gpu [--gamma G] [--contrast K]]
                 [--fg RRGGBB[AA]] [--bg RRGGBB[AA]] [--sample PATH]
  rappel-textlab compare REFERENCE.png OURS.png --out DIR [--sample PATH]
  rappel-textlab bench [--font NAME | --font-file PATH] [--size PT]
                 [--adapter hardware|software] [--sample PATH]
--font-file draws every style with that one file. --gamma, from 1.0 to
2.2, and --contrast correct the text as DirectWrite does, on the GPU
only. bench times one GPU adapter per run, so that each start-up is
measured cold.";

const SHOT: &[&str] = &[
    "out",
    "font",
    "font-file",
    "size",
    "scale",
    "aa",
    "rgba",
    "raster",
    "layout",
    "gpu",
    "gamma",
    "contrast",
    "fg",
    "bg",
    "sample",
];
const COMPARE: &[&str] = &["out", "sample"];
const BENCH: &[&str] = &["font", "font-file", "size", "adapter", "sample"];

fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("rappel-textlab: {e}");
            if e.category() == category::ARGS {
                eprintln!("{USAGE}");
            }
            ExitCode::FAILURE
        }
    }
}

struct Args {
    positional: Vec<String>,
    options: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(args: &[String]) -> Result<Args, Error> {
        let mut positional = Vec::new();
        let mut options = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let arg = &args[i];
            if let Some(name) = arg.strip_prefix("--") {
                if name == "gpu" {
                    options.push((name.to_owned(), None));
                } else {
                    let value = args
                        .get(i + 1)
                        .ok_or_else(|| failed(NO_VALUE, format_args!("--{name} needs a value")))?;
                    options.push((name.to_owned(), Some(value.clone())));
                    i += 1;
                }
            } else {
                positional.push(arg.clone());
            }
            i += 1;
        }
        Ok(Args {
            positional,
            options,
        })
    }

    fn allow(&self, names: &[&str]) -> Result<(), Error> {
        match self
            .options
            .iter()
            .find(|(n, _)| !names.contains(&n.as_str()))
        {
            Some((name, _)) => Err(failed(
                NO_SUCH_OPTION,
                format_args!("--{name} is not an option of this command"),
            )),
            None => Ok(()),
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.options
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
    }

    fn flag(&self, name: &str) -> bool {
        self.options.iter().any(|(n, _)| n == name)
    }

    fn number(&self, name: &str, default: f64, range: (f64, f64)) -> Result<f64, Error> {
        let value = match self.get(name) {
            Some(v) => v
                .parse()
                .map_err(|_| failed(BAD_VALUE, format_args!("--{name} {v} is not a number")))?,
            None => default,
        };
        if !(range.0..=range.1).contains(&value) {
            return Err(failed(
                BAD_VALUE,
                format_args!("--{name} {value} is outside {} to {}", range.0, range.1),
            ));
        }
        Ok(value)
    }
}

fn color(text: &str) -> Result<Rgba, Error> {
    let malformed = || failed(BAD_VALUE, format_args!("{text} is not RRGGBB or RRGGBBAA"));
    let byte = |i: usize| {
        text.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .ok_or_else(malformed)
    };
    match text.len() {
        6 => Ok(Rgba::opaque(byte(0)?, byte(2)?, byte(4)?)),
        8 => Ok(Rgba {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a: byte(6)?,
        }),
        _ => Err(malformed()),
    }
}

fn hex(c: [u8; 4]) -> String {
    let rgb = format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    if c[3] == 255 {
        rgb
    } else {
        format!("{rgb}{:02x}", c[3])
    }
}

fn sample(args: &Args) -> Result<Sample, Error> {
    let path = match args.get("sample") {
        Some(path) => PathBuf::from(path),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sample.txt"),
    };
    let text = std::fs::read_to_string(&path).map_err(|error| {
        failed(
            READ_FAILED,
            format_args!("cannot read {}: {error}", path.display()),
        )
    })?;
    Ok(Sample::parse(&text))
}

fn bad_choice(name: &str, value: &str, choices: &str) -> Error {
    failed(BAD_VALUE, format_args!("--{name} {value} is not {choices}"))
}

fn antialias(args: &Args) -> Result<Antialias, Error> {
    let order = match args.get("rgba") {
        None | Some("rgb") => SubpixelOrder::Rgb,
        Some("bgr") => SubpixelOrder::Bgr,
        Some("vrgb") => SubpixelOrder::Vrgb,
        Some("vbgr") => SubpixelOrder::Vbgr,
        Some(other) => return Err(bad_choice("rgba", other, "rgb, bgr, vrgb or vbgr")),
    };
    let antialias = match args.get("aa").unwrap_or("subpixel") {
        "none" => Antialias::None,
        "gray" => Antialias::Gray,
        "subpixel" => Antialias::Subpixel(order),
        other => return Err(bad_choice("aa", other, "none, gray or subpixel")),
    };
    if args.get("rgba").is_some() && !matches!(antialias, Antialias::Subpixel(_)) {
        return Err(failed(BAD_COMMAND, "--rgba needs --aa subpixel"));
    }
    Ok(antialias)
}

fn shot_options(args: &Args) -> Result<ShotOptions, Error> {
    let correction = Correction {
        gamma: args.number("gamma", 1.0, (1.0, 2.2))? as f32,
        contrast: args.number("contrast", 0.0, (0.0, 10.0))? as f32,
    };
    let gpu = args.flag("gpu");
    if correction != Correction::NONE && !gpu {
        return Err(failed(BAD_COMMAND, "--gamma and --contrast need --gpu"));
    }
    Ok(ShotOptions {
        family: args.get("font").unwrap_or("Ubuntu Mono").to_owned(),
        font_file: args.get("font-file").map(PathBuf::from),
        points: args.number("size", 13.0, (1.0, 200.0))?,
        scale: args.number("scale", 1.0, (0.5, 4.0))?,
        antialias: antialias(args)?,
        raster: match args.get("raster") {
            None | Some("skrifa") => RasterKind::Skrifa,
            #[cfg(feature = "freetype")]
            Some("freetype") => RasterKind::FreeType,
            Some(other) => {
                return Err(bad_choice(
                    "raster",
                    other,
                    "skrifa, or freetype with the freetype feature",
                ));
            }
        },
        layout: match args.get("layout").unwrap_or("device") {
            "device" => Layout::Device,
            "gtk4" => Layout::Gtk4,
            other => return Err(bad_choice("layout", other, "device or gtk4")),
        },
        gpu,
        correction,
        foreground: color(args.get("fg").unwrap_or("ffffff"))?,
        background: color(args.get("bg").unwrap_or("000000"))?,
    })
}

fn regular_face(options: &ShotOptions) -> Result<Face, Error> {
    if let Some(path) = &options.font_file {
        return Ok(Face::load(path, 0)?);
    }
    let query = FontQuery {
        family: options.family.clone(),
        weight: Weight::REGULAR,
        slant: Slant::Roman,
        points: options.points,
        dpi: DPI,
        hint_style: HintStyle::Slight,
    };
    let found = Discovery::new()?.best(&query)?;
    Ok(Face::load(&found.candidate.path, found.candidate.index)?)
}

fn required<'a>(args: &'a Args, command: &str, name: &str) -> Result<&'a str, Error> {
    args.get(name)
        .ok_or_else(|| failed(MISSING_OPTION, format_args!("{command} needs --{name}")))
}

fn run(args: &[String]) -> Result<String, Error> {
    let Some((command, rest)) = args.split_first() else {
        return BAD_COMMAND.into();
    };
    let args = Args::parse(rest)?;
    match command.as_str() {
        "shot" => {
            args.allow(SHOT)?;
            let out = required(&args, "shot", "out")?;
            let image = shot::shot(&sample(&args)?, &shot_options(&args)?)?;
            image.write_png(Path::new(out))?;
            Ok(format!("{out}: {}x{}\n", image.width, image.height))
        }
        "compare" => {
            args.allow(COMPARE)?;
            let [reference, ours] = args.positional.as_slice() else {
                return Err(failed(
                    BAD_COMMAND,
                    "compare needs a reference and our shot",
                ));
            };
            let out = PathBuf::from(required(&args, "compare", "out")?);
            std::fs::create_dir_all(&out).map_err(|error| {
                failed(
                    WRITE_FAILED,
                    format_args!("cannot create {}: {error}", out.display()),
                )
            })?;
            let report = compare::compare(
                &Image::read_png(Path::new(reference))?,
                &Image::read_png(Path::new(ours))?,
                &sample(&args)?,
            )?;
            report.montage.write_png(&out.join("montage.png"))?;
            Ok(describe(&report))
        }
        "bench" => {
            args.allow(BENCH)?;
            let options = shot_options(&args)?;
            let software = match args.get("adapter").unwrap_or("hardware") {
                "hardware" => false,
                "software" => true,
                other => return Err(bad_choice("adapter", other, "hardware or software")),
            };
            bench::bench(
                &regular_face(&options)?,
                options.points * DPI / 72.0,
                &sample(&args)?,
                &options,
                software,
            )
        }
        other => Err(failed(
            BAD_COMMAND,
            format_args!("{other} is not a command"),
        )),
    }
}

fn describe(report: &compare::Report) -> String {
    let mut out = format!(
        "reference colors: --fg {} --bg {}\nreference grid: {:?}\nours grid: {:?}\nall cells: max {}, mean {:.3}\n",
        hex(report.foreground),
        hex(report.background),
        report.reference,
        report.ours,
        report.max,
        report.mean
    );
    let mut worst: Vec<_> = report.cells.iter().filter(|c| c.ch != ' ').collect();
    worst.sort_by(|a, b| b.mean.total_cmp(&a.mean));
    out += "worst cells (row, column, char, max, mean, ink ratio, centroid shift px):\n";
    for cell in worst.iter().take(15) {
        out += &format!(
            "  {:2} {:2} U+{:04X} {:3} {:6.2} {:5.2} {:+.2}\n",
            cell.row, cell.column, cell.ch as u32, cell.max, cell.mean, cell.ink, cell.shift
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_args(extra: &[&str]) -> Args {
        let font = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../rappel-text/fixtures/fonts/AdwaitaMono-Regular.ttf");
        let mut args = vec!["--font-file".to_owned(), font.to_str().unwrap().to_owned()];
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        Args::parse(&args).unwrap()
    }

    // Exercises parsing and printing colors.
    // Simulates an opaque color, a translucent one and a malformed one.
    #[test]
    fn parses_and_prints_colors() {
        // An opaque color has no alpha byte.
        assert_eq!(color("ff8000").unwrap(), Rgba::opaque(255, 128, 0));
        assert_eq!(hex([255, 128, 0, 255]), "ff8000");
        // A translucent one keeps it both ways.
        assert_eq!(
            color("000000ba").unwrap(),
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 186
            }
        );
        assert_eq!(hex([0, 0, 0, 186]), "000000ba");
        // A malformed one is an error.
        assert_eq!(color("12345").unwrap_err().kind(), BAD_VALUE);
    }

    // Exercises the command line.
    // Simulates options with values, a flag, a positional argument, and
    // the mistakes the tool must refuse.
    #[test]
    fn parses_arguments() {
        // Options, a flag and a positional argument.
        let args: Vec<String> = ["a.png", "--size", "13", "--gpu", "--out", "x"]
            .map(String::from)
            .to_vec();
        let args = Args::parse(&args).unwrap();
        assert_eq!(args.positional, vec!["a.png"]);
        assert_eq!(args.number("size", 1.0, (1.0, 200.0)).unwrap(), 13.0);
        assert!(args.flag("gpu"));
        assert_eq!(args.get("out"), Some("x"));
        // An option without its value is an error.
        let missing = Args::parse(&["--size".to_owned()]);
        assert_eq!(missing.err().map(|e| e.kind()), Some(NO_VALUE));
        // So is an option the command does not have.
        assert_eq!(args.allow(COMPARE).unwrap_err().kind(), NO_SUCH_OPTION);
        assert!(args.allow(SHOT).is_ok());
        // And a number out of range.
        let huge = Args::parse(&["--scale".to_owned(), "1e9".to_owned()]).unwrap();
        assert_eq!(
            huge.number("scale", 1.0, (0.5, 4.0)).unwrap_err().kind(),
            BAD_VALUE
        );
    }

    // Exercises the contrast and gamma options.
    // Simulates DirectWrite's defaults on the GPU, the same without --gpu,
    // and a gamma past DirectWrite's table.
    #[test]
    fn parses_the_correction() {
        // On the GPU the options set the correction.
        let args = fixture_args(&["--gpu", "--gamma", "1.8", "--contrast", "1"]);
        let options = shot_options(&args).unwrap();
        assert_eq!(
            options.correction,
            Correction {
                gamma: 1.8,
                contrast: 1.0
            }
        );
        // Without them it is off.
        let plain = shot_options(&fixture_args(&[])).unwrap();
        assert_eq!(plain.correction, Correction::NONE);
        // The CPU path cannot apply it.
        let cpu = shot_options(&fixture_args(&["--gamma", "1.8"]));
        assert_eq!(cpu.err().map(|e| e.kind()), Some(BAD_COMMAND));
        // A gamma past the table is refused.
        let past = shot_options(&fixture_args(&["--gpu", "--gamma", "2.5"]));
        assert_eq!(past.err().map(|e| e.kind()), Some(BAD_VALUE));
    }

    // Exercises the antialiasing options.
    // Simulates `font-antialiasing` and `font-rgba-order` as GNOME names
    // their values, and an order given with grayscale.
    #[test]
    fn parses_the_antialiasing() {
        let antialias = |args: &[&str]| shot_options(&fixture_args(args)).map(|o| o.antialias);
        // Subpixel in the RGB order by default.
        assert_eq!(
            antialias(&[]).unwrap(),
            Antialias::Subpixel(SubpixelOrder::Rgb)
        );
        // Each mode and each order.
        assert_eq!(antialias(&["--aa", "none"]).unwrap(), Antialias::None);
        assert_eq!(antialias(&["--aa", "gray"]).unwrap(), Antialias::Gray);
        assert_eq!(
            antialias(&["--rgba", "vbgr"]).unwrap(),
            Antialias::Subpixel(SubpixelOrder::Vbgr)
        );
        assert_eq!(
            antialias(&["--aa", "subpixel", "--rgba", "bgr"]).unwrap(),
            Antialias::Subpixel(SubpixelOrder::Bgr)
        );
        // An unknown value and an order without subpixel are refused.
        let unknown = antialias(&["--rgba", "rgbw"]);
        assert_eq!(unknown.err().map(|e| e.kind()), Some(BAD_VALUE));
        let gray = antialias(&["--aa", "gray", "--rgba", "bgr"]);
        assert_eq!(gray.err().map(|e| e.kind()), Some(BAD_COMMAND));
    }

    // Exercises a whole shot and a comparison with itself.
    // Simulates the bundled sample in the fixture font on the CPU, which
    // must find its own registration marks and match itself exactly.
    #[test]
    fn shoots_the_sample_and_matches_itself() {
        // Skip without fontconfig, which fallback needs.
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        // Shoot the sample in grayscale.
        let args = fixture_args(&["--aa", "gray"]);
        let sample = sample(&args).unwrap();
        let image = shot::shot(&sample, &shot_options(&args).unwrap()).unwrap();
        // Adwaita Mono 13 has 10x22 cells, so the grid is 400x242.
        assert_eq!((image.width, image.height), (400, 242));
        // The shot matches itself and finds its own cells.
        let report = compare::compare(&image, &image, &sample).unwrap();
        assert_eq!(report.reference.cell_width, 10.0);
        assert_eq!(report.max, 0);
    }

    // Exercises the GTK 4 layout at a fractional scale.
    // Simulates Ptyxis at 125%: cells measured at scale 1 and placed at a
    // quarter-pixel phase, which the grid search must still find.
    #[test]
    fn shoots_the_gtk4_layout_at_a_fractional_scale() {
        // Skip without fontconfig, which fallback needs.
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        // Shoot the sample with logical 10x22 cells at 1.25.
        let args = fixture_args(&["--aa", "gray", "--layout", "gtk4", "--scale", "1.25"]);
        let sample = sample(&args).unwrap();
        let image = shot::shot(&sample, &shot_options(&args).unwrap()).unwrap();
        // 40 columns of 12.5 px and 11 rows of 27.5 px, rounded up.
        assert_eq!((image.width, image.height), (500, 303));
        // The grid search finds the fractional cells.
        let report = compare::compare(&image, &image, &sample).unwrap();
        assert!((report.reference.cell_width - 12.5).abs() < 0.05);
    }
}
