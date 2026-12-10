use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use rappel_harness::{
    App, Error, Report, Runs, Session, SessionOptions, Setting, Subject, Then, Typed, Workload,
    errors::kind::*, measure, reference, run_to_end, summary,
};

const USAGE: &str = "usage: measure [--rappel PATH] [--ptyxis PATH] [--foot PATH] \
                     [--alacritty PATH] \
                     [--starts N] [--keys N] [--exits N] [--pause MS] [--flood MS] \
                     [--vtebench PATH --benchmarks DIR]";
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
const SHELL_STARTED: &str = "the shell started";
const GRID_CHANGED: &str = "the panes take the grids of their areas in a new grid";
const BENCH_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const GRID_TRIES: u32 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Grid {
    cols: u16,
    rows: u16,
}

#[derive(Debug, PartialEq, Eq)]
struct Bench {
    vtebench: PathBuf,
    benchmarks: PathBuf,
}

struct Throughput {
    name: String,
    grid: Option<Grid>,
    results: Vec<(String, Vec<i64>)>,
}

#[derive(Debug, PartialEq, Eq)]
struct Options {
    rappel: Option<PathBuf>,
    ptyxis: Option<PathBuf>,
    foot: Option<PathBuf>,
    alacritty: Option<PathBuf>,
    runs: Runs,
    bench: Option<Bench>,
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
        bench: None,
    };
    let (mut vtebench, mut benchmarks) = (None, None);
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
            "--vtebench" => vtebench = Some(PathBuf::from(value)),
            "--benchmarks" => benchmarks = Some(PathBuf::from(value)),
            _ => return None,
        }
    }
    options.bench = match (vtebench, benchmarks) {
        (Some(vtebench), Some(benchmarks)) => Some(Bench {
            vtebench: absolute(&vtebench),
            benchmarks: absolute(&benchmarks),
        }),
        (None, None) => None,
        _ => return None,
    };
    Some(options)
}

fn run(options: &Options) -> Result<(), Error> {
    println!(
        "| Client | Start-up, median (min to max) | Exit, median (min to max) | Latency min | median | p95 | max | Jitter | Missed | Idle changes |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut notes = Vec::new();
    let mut pacing = Vec::new();
    let mut throughput = Vec::new();
    let mut grid = None;
    for (subject, apps) in subjects(options)? {
        let mut session = Session::start(SessionOptions {
            apps: apps.clone(),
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
        let log = fs::read_to_string(session.dir().join("log").join("rappel")).ok();
        if let Some(adapter) = log.as_deref().and_then(adapter) {
            notes.push(format!("{}: {adapter}", subject.name));
        }
        if subject.name == "rappel" {
            grid = log.as_deref().and_then(grid_of);
        }
        drop(session);
        if let Some(bench) = &options.bench
            && subject.app_id != reference::APP_ID
            && let Some(result) = vtebench(bench, &subject, apps, grid)?
        {
            throughput.push(result);
        }
    }
    if !throughput.is_empty() {
        println!("\n{}", throughput_table(&throughput));
        println!("\nThe median time of a vtebench sample, of 1 MiB or more; lower is faster.");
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

fn vtebench(
    bench: &Bench,
    subject: &Subject,
    apps: Vec<App>,
    grid: Option<Grid>,
) -> Result<Option<Throughput>, Error> {
    let settings = match (subject.name.as_str(), grid) {
        ("ptyxis", Some(grid)) => ptyxis_settings(grid),
        _ => Vec::new(),
    };
    let mut session = Session::start(SessionOptions {
        apps,
        settings,
        ..SessionOptions::default()
    })?;
    let files = |extension: &str| session.dir().join(format!("vtebench.{extension}"));
    let (script, dat, size) = (files("sh"), files("dat"), files("size"));
    let Some(workload) = bench_workload(&subject.name, &script, grid) else {
        return Ok(None);
    };
    let path = env::var_os("PATH").unwrap_or_default();
    let quit = (subject.name == "rappel").then_some(subject.program.as_path());
    let text = bench_script(bench, &path, &dat, &size, grid, quit).ok_or_else(|| {
        tracing::warn!("a path of vtebench cannot be written into a script");
        SPAWN_FAILED
    })?;
    fs::write(&script, text)
        .and_then(|()| fs::set_permissions(&script, fs::Permissions::from_mode(0o755)))
        .map_err(|error| {
            tracing::warn!(%error, script = %script.display(), "cannot write the script of vtebench");
            DIR_FAILED
        })?;
    if let Err(error) = run_to_end(&mut session, subject, &workload, BENCH_TIMEOUT) {
        session.keep();
        return Err(error);
    }
    let results = fs::read_to_string(&dat)
        .ok()
        .as_deref()
        .map(results_of)
        .unwrap_or_default();
    if results.iter().all(|(_, samples)| samples.is_empty()) {
        tracing::warn!(name = subject.name, dat = %dat.display(), "vtebench wrote no samples");
        session.keep();
        return NO_SAMPLES.into();
    }
    Ok(Some(Throughput {
        name: subject.name.clone(),
        grid: fs::read_to_string(&size).ok().as_deref().and_then(size_of),
        results,
    }))
}

fn rappel_workload(shell: OsString) -> Workload {
    Workload {
        args: vec!["run".into()],
        env: vec![("RAPPEL_LOG", "info".into()), ("SHELL", shell)],
        then: Some(Then {
            args: vec!["show".into()],
            after: "rappel owns its name",
        }),
    }
}

fn bench_workload(name: &str, script: &Path, grid: Option<Grid>) -> Option<Workload> {
    let script = script.as_os_str().to_owned();
    let size = |flags: fn(Grid) -> Vec<String>| {
        grid.map(flags)
            .unwrap_or_default()
            .into_iter()
            .map(OsString::from)
    };
    match name {
        "rappel" => Some(rappel_workload(script)),
        "ptyxis" => Some(Workload {
            args: vec!["-s".into(), "--".into(), script],
            env: vec![("PATH", OsString::new())],
            then: None,
        }),
        "foot" => Some(Workload {
            args: size(|grid| vec!["-W".to_owned(), format!("{}x{}", grid.cols, grid.rows)])
                .chain([script])
                .collect(),
            env: Vec::new(),
            then: None,
        }),
        "alacritty" => Some(Workload {
            args: size(|grid| {
                vec![
                    "-o".to_owned(),
                    format!("window.dimensions.columns={}", grid.cols),
                    "-o".to_owned(),
                    format!("window.dimensions.lines={}", grid.rows),
                ]
            })
            .chain(["-e".into(), script])
            .collect(),
            env: Vec::new(),
            then: None,
        }),
        _ => None,
    }
}

fn bench_script(
    bench: &Bench,
    path: &OsStr,
    dat: &Path,
    size: &Path,
    grid: Option<Grid>,
    quit: Option<&Path>,
) -> Option<String> {
    let wait = grid.map_or(String::new(), |grid| {
        format!(
            "tries=0\nwhile [ \"$(stty size)\" != '{} {}' ] && [ $tries -lt {GRID_TRIES} ]; do\n    \
             sleep 0.1\n    tries=$((tries + 1))\ndone\n",
            grid.rows, grid.cols
        )
    });
    let quit = match quit {
        Some(program) => format!("{} quit\n", quote(program.as_os_str())?),
        None => String::new(),
    };
    Some(format!(
        "#!/bin/sh\nPATH={}\nexport PATH\n{wait}{} -b {} --dat {}\nstty size > {}\n{quit}",
        quote(path)?,
        quote(bench.vtebench.as_os_str())?,
        quote(bench.benchmarks.as_os_str())?,
        quote(dat.as_os_str())?,
        quote(size.as_os_str())?
    ))
}

fn quote(text: &OsStr) -> Option<String> {
    Some(format!("'{}'", text.to_str()?.replace('\'', "'\\''")))
}

fn ptyxis_settings(grid: Grid) -> Vec<Setting> {
    [
        ("restore-window-size", "false".to_owned()),
        ("default-columns", grid.cols.to_string()),
        ("default-rows", grid.rows.to_string()),
    ]
    .into_iter()
    .map(|(key, value)| Setting {
        path: "org/gnome/Ptyxis".to_owned(),
        key: key.to_owned(),
        value,
    })
    .collect()
}

fn grid_of(log: &str) -> Option<Grid> {
    let line = log
        .lines()
        .rev()
        .find(|line| line.contains(SHELL_STARTED) || line.contains(GRID_CHANGED))?;
    let field = |name: &str| {
        line.split_whitespace()
            .find_map(|word| word.strip_prefix(name)?.parse().ok())
    };
    Some(Grid {
        cols: field("cols=")?,
        rows: field("rows=")?,
    })
}

fn size_of(text: &str) -> Option<Grid> {
    let mut numbers = text.split_whitespace().map(|word| word.parse().ok());
    let rows = numbers.next()??;
    let cols = numbers.next()??;
    Some(Grid { cols, rows })
}

fn results_of(dat: &str) -> Vec<(String, Vec<i64>)> {
    let mut lines = dat.lines();
    let names: Vec<&str> = lines
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let mut samples = vec![Vec::new(); names.len()];
    for line in lines {
        for (column, cell) in samples.iter_mut().zip(line.split_whitespace()) {
            if let Ok(sample) = cell.parse() {
                column.push(sample);
            }
        }
    }
    names.into_iter().map(str::to_owned).zip(samples).collect()
}

fn throughput_table(throughput: &[Throughput]) -> String {
    let names: Vec<&str> = throughput.iter().map(|run| run.name.as_str()).collect();
    let mut lines = vec![
        format!("| Benchmark | {} |", names.join(" | ")),
        format!("|{}", " --- |".repeat(names.len() + 1)),
    ];
    let grids: Vec<String> = throughput
        .iter()
        .map(|run| {
            run.grid.map_or("-".to_owned(), |grid| {
                format!("{}x{}", grid.cols, grid.rows)
            })
        })
        .collect();
    lines.push(format!("| Grid | {} |", grids.join(" | ")));
    let mut benchmarks: Vec<&str> = Vec::new();
    for (name, _) in throughput.iter().flat_map(|run| &run.results) {
        if !benchmarks.contains(&name.as_str()) {
            benchmarks.push(name);
        }
    }
    for benchmark in benchmarks {
        let cells: Vec<String> = throughput
            .iter()
            .map(|run| {
                run.results
                    .iter()
                    .find(|(name, _)| name == benchmark)
                    .and_then(|(_, samples)| summary(samples))
                    .map_or("-".to_owned(), |samples| format!("{} ms", samples.median))
            })
            .collect();
        lines.push(format!("| {benchmark} | {} |", cells.join(" | ")));
    }
    lines.join("\n")
}

fn subjects(options: &Options) -> Result<Vec<(Subject, Vec<App>)>, Error> {
    let measure = env::current_exe().map_err(|error| {
        tracing::warn!(%error, "cannot find the measure binary");
        SPAWN_FAILED
    })?;
    let workload = |args: &[&str]| Workload {
        args: args.iter().map(OsString::from).collect(),
        env: Vec::new(),
        then: None,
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
                cat: rappel_workload(CAT_SHELL.into()),
                flood: rappel_workload(FLOOD_SHELL.into()),
                ..terminal("rappel", rappel, &[], &[], RAPPEL_ID)
            },
            vec![App {
                id: RAPPEL_ID.to_owned(),
                exec: absolute(rappel),
                shortcuts: vec![("toggle".to_owned(), "F12".to_owned())],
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
        // vtebench needs both its binary and its benchmarks.
        let options = parse(args(&["--vtebench", "/v", "--benchmarks", "/b"])).unwrap();
        assert_eq!(
            options.bench,
            Some(Bench {
                vtebench: PathBuf::from("/v"),
                benchmarks: PathBuf::from("/b"),
            })
        );
        assert_eq!(parse(args(&[])).unwrap().bench, None);
        assert_eq!(parse(args(&["--vtebench", "/v"])), None);
        assert_eq!(parse(args(&["--benchmarks", "/b"])), None);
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

    // Exercises the command that runs vtebench in each terminal.
    // Simulates the terminals given a grid of 142 by 18, and foot without
    // one, which is what it gets when rappel is not measured.
    #[test]
    fn runs_vtebench_at_the_grid_of_rappel() {
        let grid = Grid {
            cols: 142,
            rows: 18,
        };
        let script = Path::new("/d/x.sh");
        let workload = |name| bench_workload(name, script, Some(grid)).unwrap();
        // rappel runs the script as its shell.
        let rappel = workload("rappel");
        assert_eq!(rappel.args, ["run"]);
        assert!(rappel.env.contains(&("SHELL", "/d/x.sh".into())));
        // Its band shows once rappel show reaches it.
        let then = rappel.then.unwrap();
        assert_eq!(then.args, ["show"]);
        assert_eq!(then.after, "rappel owns its name");
        // Ptyxis runs it without systemd-run, and takes its grid from
        // GSettings.
        let ptyxis = workload("ptyxis");
        assert_eq!(ptyxis.args, ["-s", "--", "/d/x.sh"]);
        assert_eq!(ptyxis.env, [("PATH", OsString::new())]);
        let settings = ptyxis_settings(grid);
        let keys: Vec<_> = settings
            .iter()
            .map(|setting| {
                (
                    setting.path.as_str(),
                    setting.key.as_str(),
                    setting.value.as_str(),
                )
            })
            .collect();
        assert_eq!(
            keys,
            [
                ("org/gnome/Ptyxis", "restore-window-size", "false"),
                ("org/gnome/Ptyxis", "default-columns", "142"),
                ("org/gnome/Ptyxis", "default-rows", "18"),
            ]
        );
        // foot and Alacritty take the grid on their command lines.
        assert_eq!(workload("foot").args, ["-W", "142x18", "/d/x.sh"]);
        assert_eq!(
            workload("alacritty").args,
            [
                "-o",
                "window.dimensions.columns=142",
                "-o",
                "window.dimensions.lines=18",
                "-e",
                "/d/x.sh"
            ]
        );
        // Without a grid foot keeps its own size, and the reference client
        // runs no vtebench.
        let foot = bench_workload("foot", script, None).unwrap();
        assert_eq!(foot.args, ["/d/x.sh"]);
        assert_eq!(bench_workload("reference", script, Some(grid)), None);
    }

    // Exercises the script that runs vtebench.
    // Simulates paths of which one holds a single quote, with a grid to
    // wait for and without one, and with a program to quit and without
    // one.
    #[test]
    fn writes_the_script_of_vtebench() {
        let bench = Bench {
            vtebench: PathBuf::from("/v/vtebench"),
            benchmarks: PathBuf::from("/v/it's"),
        };
        let script = |grid, quit| {
            bench_script(
                &bench,
                OsStr::new("/usr/bin:/bin"),
                Path::new("/d/x.dat"),
                Path::new("/d/x.size"),
                grid,
                quit,
            )
            .unwrap()
        };
        // Without a grid the script sets PATH, runs vtebench and then
        // writes the grid of its terminal, every path quoted for the shell.
        let run = "'/v/vtebench' -b '/v/it'\\''s' --dat '/d/x.dat'\nstty size > '/d/x.size'\n";
        assert_eq!(
            script(None, None),
            format!("#!/bin/sh\nPATH='/usr/bin:/bin'\nexport PATH\n{run}")
        );
        // With a grid it first waits up to 5 s for the terminal to take it,
        // which stty gives as rows and columns.
        let wait = "tries=0\n\
                    while [ \"$(stty size)\" != '18 142' ] && [ $tries -lt 50 ]; do\n    \
                    sleep 0.1\n    tries=$((tries + 1))\ndone\n";
        assert_eq!(
            script(
                Some(Grid {
                    cols: 142,
                    rows: 18
                }),
                None
            ),
            format!("#!/bin/sh\nPATH='/usr/bin:/bin'\nexport PATH\n{wait}{run}")
        );
        // With a program to quit it ends by quitting it, its path quoted.
        assert_eq!(
            script(None, Some(Path::new("/r/it's/rappel"))),
            format!(
                "#!/bin/sh\nPATH='/usr/bin:/bin'\nexport PATH\n{run}'/r/it'\\''s/rappel' quit\n"
            )
        );
    }

    // Exercises reading the results of a vtebench run.
    // Simulates the log of rappel, the grid that stty wrote and a DAT file
    // whose second benchmark took fewer samples than the first.
    #[test]
    fn reads_the_grid_and_the_samples() {
        // rappel logs its grid when its shell starts.
        let log = "2026-11-11T10:00:00Z  INFO rappel: the shell started pid=7 cols=142 rows=18\n";
        assert_eq!(
            grid_of(log),
            Some(Grid {
                cols: 142,
                rows: 18
            })
        );
        // A hidden start begins its shell at an estimate, and the grid of
        // the shown band, which a later line logs, wins.
        let log = format!(
            "{log}2026-11-11T10:00:01Z  INFO rappel: the panes take the grids of their areas in a new grid cols=142 rows=16\n"
        );
        assert_eq!(
            grid_of(&log),
            Some(Grid {
                cols: 142,
                rows: 16
            })
        );
        assert_eq!(grid_of("2026-11-11T10:00:00Z  INFO rappel: start\n"), None);
        // stty writes the rows before the columns.
        assert_eq!(
            size_of("18 142\n"),
            Some(Grid {
                cols: 142,
                rows: 18
            })
        );
        assert_eq!(size_of(""), None);
        // A benchmark without a sample in a row has a placeholder there.
        let dat = "dense_cells scrolling \n10 4 \n12 _ \n";
        assert_eq!(
            results_of(dat),
            [
                ("dense_cells".to_owned(), vec![10, 12]),
                ("scrolling".to_owned(), vec![4]),
            ]
        );
        assert!(results_of("").is_empty());
    }

    // Exercises the throughput table.
    // Simulates two terminals, one of which ran a benchmark the other did
    // not, and one whose grid is unknown.
    #[test]
    fn writes_the_throughput_table() {
        let run = |name: &str, grid, results: Vec<(&str, Vec<i64>)>| Throughput {
            name: name.to_owned(),
            grid,
            results: results
                .into_iter()
                .map(|(name, samples)| (name.to_owned(), samples))
                .collect(),
        };
        let table = throughput_table(&[
            run(
                "rappel",
                Some(Grid {
                    cols: 142,
                    rows: 18,
                }),
                vec![("dense_cells", vec![12, 10, 11]), ("unicode", vec![5])],
            ),
            run("foot", None, vec![("dense_cells", vec![8])]),
        ]);
        // Each cell holds the median of the samples, and a dash where
        // there are none.
        assert_eq!(
            table,
            "| Benchmark | rappel | foot |\n\
             | --- | --- | --- |\n\
             | Grid | 142x18 | - |\n\
             | dense_cells | 11 ms | 8 ms |\n\
             | unicode | 5 ms | - |"
        );
    }
}
