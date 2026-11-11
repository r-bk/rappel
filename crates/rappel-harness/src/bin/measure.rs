use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use rappel_harness::{
    App, Error, Report, Runs, Session, SessionOptions, Subject, Typed, Workload, errors::kind::*,
    measure, reference, summary,
};

const USAGE: &str = "usage: measure [--rappel PATH] [--ptyxis PATH] [--foot PATH] \
                     [--alacritty PATH] \
                     [--starts N] [--keys N] [--exits N] [--pause MS] [--flood MS]";
const RAPPEL_ID: &str = "io.rbk.rappel";
const CAT: [&str; 3] = ["sh", "-c", "cat > /dev/null"];
const CAT_SHELL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/cat.sh");
const FLOOD: [&str; 2] = ["seq", "1000000000"];
const FLOOD_SHELL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/flood.sh");
const PTYXIS_ID: &str = "org.gnome.Ptyxis";
const PTYXIS_CAT: [&str; 5] = ["-s", "--", "/bin/sh", "-c", "/bin/cat > /dev/null"];
const PTYXIS_FLOOD: [&str; 4] = ["-s", "--", "/bin/seq", "1000000000"];
const GAP: Duration = Duration::from_millis(157);
const PAUSE: Duration = Duration::from_millis(300);
const FLOOD_TIME: Duration = Duration::from_secs(2);
const ADAPTER: &str = "the band is drawn by this GPU";

#[derive(Debug, PartialEq, Eq)]
struct Options {
    rappel: Option<PathBuf>,
    ptyxis: Option<PathBuf>,
    foot: Option<PathBuf>,
    alacritty: Option<PathBuf>,
    runs: Runs,
}

fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let Some(options) = parse(env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("measure: {error}");
            ExitCode::FAILURE
        }
    }
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Options> {
    let mut options = Options {
        rappel: None,
        ptyxis: None,
        foot: None,
        alacritty: None,
        runs: Runs {
            starts: 5,
            keys: 40,
            exits: 5,
            gap: GAP,
            pause: PAUSE,
            flood: FLOOD_TIME,
        },
    };
    while let Some(flag) = args.next() {
        let value = args.next()?;
        match flag.to_str()? {
            "--rappel" => options.rappel = Some(value.into()),
            "--ptyxis" => options.ptyxis = Some(value.into()),
            "--foot" => options.foot = Some(value.into()),
            "--alacritty" => options.alacritty = Some(value.into()),
            "--starts" => options.runs.starts = value.to_str()?.parse().ok()?,
            "--keys" => options.runs.keys = value.to_str()?.parse().ok()?,
            "--exits" => options.runs.exits = value.to_str()?.parse().ok()?,
            "--pause" => options.runs.pause = Duration::from_millis(value.to_str()?.parse().ok()?),
            "--flood" => options.runs.flood = Duration::from_millis(value.to_str()?.parse().ok()?),
            _ => return None,
        }
    }
    Some(options)
}

fn run(options: &Options) -> Result<(), Error> {
    println!(
        "| Client | Start-up, median (min to max) | Exit, median (min to max) | Latency min | median | p95 | max | Jitter | Missed | Idle changes |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut notes = Vec::new();
    let mut pacing = Vec::new();
    for (subject, apps) in subjects(options)? {
        let mut session = Session::start(SessionOptions {
            apps,
            ..SessionOptions::default()
        })?;
        let report = match measure(&mut session, &subject, &options.runs) {
            Ok(report) => report,
            Err(error) => {
                session.keep();
                return Err(error);
            }
        };
        println!("{}", row(&subject.name, &report));
        pacing.push(pacing_row(&subject.name, &report.intervals));
        let log = fs::read_to_string(session.dir().join("log").join("rappel"));
        if let Some(adapter) = log.ok().as_deref().and_then(adapter) {
            notes.push(format!("{}: {adapter}", subject.name));
        }
    }
    if !options.runs.flood.is_zero() {
        println!("\n| Client | Frames per second | Interval min | median | p95 | max |");
        println!("| --- | --- | --- | --- | --- | --- |");
        for row in pacing {
            println!("{row}");
        }
    }
    for note in notes {
        println!("\n{note}");
    }
    Ok(())
}

fn subjects(options: &Options) -> Result<Vec<(Subject, Vec<App>)>, Error> {
    let measure = env::current_exe().map_err(|error| {
        tracing::warn!(%error, "cannot find the measure binary");
        SPAWN_FAILED
    })?;
    let workload = |args: &[&str]| Workload {
        args: args.iter().map(OsString::from).collect(),
        env: Vec::new(),
    };
    let terminal =
        |name: &str, program: &Path, cat: &[&str], flood: &[&str], app_id: &str| Subject {
            name: name.to_owned(),
            program: absolute(program),
            cat: workload(cat),
            flood: workload(flood),
            app_id: app_id.to_owned(),
            typed: Typed::TopHalf,
        };
    let mut subjects = vec![(
        Subject {
            typed: Typed::Middle,
            ..terminal(
                "reference",
                &measure.with_file_name("reference"),
                &[],
                &["--animate"],
                reference::APP_ID,
            )
        },
        Vec::new(),
    )];
    if let Some(rappel) = &options.rappel {
        subjects.push((
            Subject {
                cat: Workload {
                    args: Vec::new(),
                    env: vec![("RAPPEL_LOG", "info".into()), ("SHELL", CAT_SHELL.into())],
                },
                flood: Workload {
                    args: Vec::new(),
                    env: vec![("RAPPEL_LOG", "info".into()), ("SHELL", FLOOD_SHELL.into())],
                },
                ..terminal("rappel", rappel, &[], &[], RAPPEL_ID)
            },
            vec![App {
                id: RAPPEL_ID.to_owned(),
                exec: absolute(rappel),
                shortcuts: vec![("toggle".to_owned(), "F11".to_owned())],
            }],
        ));
    }
    if let Some(ptyxis) = &options.ptyxis {
        subjects.push((
            Subject {
                cat: Workload {
                    env: vec![("PATH", OsString::new())],
                    ..workload(&PTYXIS_CAT)
                },
                flood: Workload {
                    env: vec![("PATH", OsString::new())],
                    ..workload(&PTYXIS_FLOOD)
                },
                ..terminal("ptyxis", ptyxis, &[], &[], PTYXIS_ID)
            },
            Vec::new(),
        ));
    }
    if let Some(foot) = &options.foot {
        subjects.push((terminal("foot", foot, &CAT, &FLOOD, "foot"), Vec::new()));
    }
    if let Some(alacritty) = &options.alacritty {
        let cat = [&["-e"][..], &CAT[..]].concat();
        let flood = [&["-e"][..], &FLOOD[..]].concat();
        subjects.push((
            terminal("alacritty", alacritty, &cat, &flood, "Alacritty"),
            Vec::new(),
        ));
    }
    Ok(subjects)
}

fn row(name: &str, report: &Report) -> String {
    let ms = |time: i64| format!("{:.1} ms", time as f64 / 1e6);
    let range = |values: &[i64]| {
        summary(values).map_or("-".to_owned(), |values| {
            format!(
                "{} ({} to {})",
                ms(values.median),
                ms(values.min),
                ms(values.max)
            )
        })
    };
    let (starts, exits) = (range(&report.starts), range(&report.exits));
    let latency =
        summary(&report.latencies).map_or(std::array::from_fn(|_| "-".to_owned()), |latency| {
            [
                ms(latency.min),
                ms(latency.median),
                ms(latency.p95),
                ms(latency.max),
                ms(latency.p95 - latency.min),
            ]
        });
    format!(
        "| {name} | {starts} | {exits} | {} | {} | {} | {} | {} | {} | {} |",
        latency[0], latency[1], latency[2], latency[3], latency[4], report.missed, report.idle
    )
}

fn pacing_row(name: &str, intervals: &[i64]) -> String {
    let Some(interval) = summary(intervals) else {
        return format!("| {name} | - | - | - | - | - |");
    };
    let total: i64 = intervals.iter().sum();
    let ms = |time: i64| format!("{:.1} ms", time as f64 / 1e6);
    format!(
        "| {name} | {:.1} | {} | {} | {} | {} |",
        intervals.len() as f64 * 1e9 / total as f64,
        ms(interval.min),
        ms(interval.median),
        ms(interval.p95),
        ms(interval.max)
    )
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned())
}

fn adapter(log: &str) -> Option<String> {
    let line = log.lines().rev().find(|line| line.contains(ADAPTER))?;
    let (_, fields) = line.split_once(ADAPTER)?;
    Some(fields.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = OsString> {
        list.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    }

    // Exercises the command line of the measure binary.
    // Simulates a run without options, one that names every terminal, the
    // counts and the pause, and lines with a flag that is unknown, lacks
    // its value or has a count that is not a number.
    #[test]
    fn reads_the_terminals_and_the_counts() {
        // Without options, only the reference client runs, with the
        // default counts.
        let options = parse(args(&[])).unwrap();
        assert_eq!((options.rappel, options.ptyxis), (None, None));
        assert_eq!((options.foot, options.alacritty), (None, None));
        assert_eq!((options.runs.starts, options.runs.keys), (5, 40));
        assert_eq!(options.runs.exits, 5);
        assert_eq!(options.runs.pause, Duration::from_millis(300));
        assert_eq!(options.runs.flood, Duration::from_secs(2));
        // Each flag sets its terminal or its count.
        let options = parse(args(&[
            "--rappel",
            "/r",
            "--ptyxis",
            "/p",
            "--foot",
            "/f",
            "--alacritty",
            "/a",
            "--starts",
            "3",
            "--keys",
            "10",
            "--exits",
            "2",
            "--pause",
            "6000",
            "--flood",
            "500",
        ]))
        .unwrap();
        assert_eq!(options.rappel, Some(PathBuf::from("/r")));
        assert_eq!(options.ptyxis, Some(PathBuf::from("/p")));
        assert_eq!(options.foot, Some(PathBuf::from("/f")));
        assert_eq!(options.alacritty, Some(PathBuf::from("/a")));
        assert_eq!((options.runs.starts, options.runs.keys), (3, 10));
        assert_eq!(options.runs.exits, 2);
        assert_eq!(options.runs.pause, Duration::from_secs(6));
        assert_eq!(options.runs.flood, Duration::from_millis(500));
        // A wrong command line gives no options.
        assert_eq!(parse(args(&["--terminal", "/t"])), None);
        assert_eq!(parse(args(&["--foot"])), None);
        assert_eq!(parse(args(&["--keys", "many"])), None);
    }

    // Exercises the subject that measures rappel.
    // Simulates a command line that names rappel: it runs cat, and then a
    // flood of output, through scripts given as its shell.
    #[test]
    fn runs_rappel_on_cat() {
        let options = parse(args(&["--rappel", "/r"])).unwrap();
        let subjects = subjects(&options).unwrap();
        // rappel follows the reference client, with its hotkey bound.
        let (rappel, apps) = &subjects[1];
        assert_eq!(rappel.program, PathBuf::from("/r"));
        assert_eq!(apps.len(), 1);
        // Keys echo along the top of the band, as in the other terminals.
        assert_eq!(rappel.typed, Typed::TopHalf);
        // Its shells are the scripts, which can be run.
        assert!(rappel.cat.env.contains(&("SHELL", CAT_SHELL.into())));
        assert!(rappel.flood.env.contains(&("SHELL", FLOOD_SHELL.into())));
        for script in [CAT_SHELL, FLOOD_SHELL] {
            let mode = fs::metadata(script).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111);
        }
    }

    // Exercises the subject that measures Ptyxis.
    // Simulates a command line that names Ptyxis: it runs cat, and then a
    // flood of output, without systemd-run, which the session cannot reach.
    #[test]
    fn runs_ptyxis_on_cat_without_a_path() {
        let options = parse(args(&["--ptyxis", "/p"])).unwrap();
        let subjects = subjects(&options).unwrap();
        // Ptyxis follows the reference client.
        let names: Vec<_> = subjects.iter().map(|(subject, _)| &subject.name).collect();
        assert_eq!(names, ["reference", "ptyxis"]);
        // It gets an empty PATH, so that it finds no systemd-run, and its
        // command by absolute paths.
        let ptyxis = &subjects[1].0;
        assert_eq!(ptyxis.program, PathBuf::from("/p"));
        assert_eq!(ptyxis.cat.env, [("PATH", OsString::new())]);
        assert_eq!(ptyxis.cat.args, PTYXIS_CAT.map(OsString::from));
        assert_eq!(ptyxis.flood.env, [("PATH", OsString::new())]);
        assert_eq!(ptyxis.flood.args, PTYXIS_FLOOD.map(OsString::from));
        assert_eq!(ptyxis.app_id, "org.gnome.Ptyxis");
    }

    // Exercises reading the GPU that rappel drew with from its log.
    // Simulates a log whose adapter line comes between others, and a log
    // without one.
    #[test]
    fn reads_the_adapter_from_the_log_of_rappel() {
        // The fields after the message name the adapter.
        let log = "2026-11-04T10:00:00Z  INFO rappel: start\n\
                   2026-11-04T10:00:01Z  INFO rappel: the band is drawn by this GPU \
                   adapter=\"Intel\" software=false\n\
                   2026-11-04T10:00:02Z  INFO rappel: the hotkey is bound\n";
        assert_eq!(
            adapter(log),
            Some("adapter=\"Intel\" software=false".to_owned())
        );
        // A log without that line names no adapter.
        assert_eq!(adapter("2026-11-04T10:00:00Z  INFO rappel: start\n"), None);
    }

    // Exercises the row of the results table.
    // Simulates a client measured with two starts, one exit and two keys,
    // one of them missed, and a client that gave no times.
    #[test]
    fn writes_a_row_of_milliseconds() {
        // Times in nanoseconds are written in milliseconds, with the
        // spread of the latency as its jitter.
        let report = Report {
            starts: vec![120_000_000, 100_000_000],
            latencies: vec![9_000_000, 25_500_000],
            exits: vec![14_000_000],
            intervals: Vec::new(),
            missed: 1,
            idle: 0,
        };
        assert_eq!(
            row("foot", &report),
            "| foot | 120.0 ms (100.0 ms to 120.0 ms) | 14.0 ms (14.0 ms to 14.0 ms) | 9.0 ms | 25.5 ms | 25.5 ms | 25.5 ms | 16.5 ms | 1 | 0 |"
        );
        // Without times, the cells hold a dash.
        assert_eq!(
            row("rappel", &Report::default()),
            "| rappel | - | - | - | - | - | - | - | 0 | 0 |"
        );
    }

    // Exercises the row of the frame pacing table.
    // Simulates a client whose frames changed every 16.7 ms but once, when
    // it skipped a refresh, and a client that gave no intervals.
    #[test]
    fn writes_a_row_of_frame_intervals() {
        // Three intervals over 66.7 ms give 45 frames per second.
        let intervals = [16_700_000, 33_300_000, 16_700_000];
        assert_eq!(
            pacing_row("foot", &intervals),
            "| foot | 45.0 | 16.7 ms | 16.7 ms | 33.3 ms | 33.3 ms |"
        );
        // Without intervals, the cells hold a dash.
        assert_eq!(pacing_row("rappel", &[]), "| rappel | - | - | - | - | - |");
    }
}
