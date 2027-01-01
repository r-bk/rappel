mod archive;
mod collect;
mod private;
mod process;
mod system;

use std::{
    env,
    io::{self, BufRead, ErrorKind, IsTerminal, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use jiff::{Timestamp, tz::TimeZone};
use rustix::{
    fs::{Access, access},
    process::{Uid, geteuid},
    rand::{GetRandomFlags, getrandom},
};
use signal_hook::{consts::SIGINT, flag::register_conditional_shutdown};

use self::private::{Private, printable};
use crate::errors::CommandError;

const SIZE: usize = 1 << 20;
const PAGER: &str = "less";
const INTERRUPTED: i32 = 130;
const NOT_RUN: [i32; 2] = [126, 127];
const QUESTIONS: [&str; 3] = [
    "What happened?",
    "What did you expect instead?",
    "When does it happen, and how often?",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    name: &'static str,
    about: &'static str,
    command: Option<String>,
    text: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Choice {
    Write,
    Stop,
    Show(usize),
    Drop(usize),
    Unknown,
}

struct Interrupts(Arc<AtomicBool>);

impl Interrupts {
    fn new() -> Interrupts {
        let ends = Arc::new(AtomicBool::new(true));
        let _ = register_conditional_shutdown(SIGINT, INTERRUPTED, Arc::clone(&ends));
        Interrupts(ends)
    }

    fn outlive<T>(&self, child: impl FnOnce() -> T) -> T {
        self.0.store(false, Ordering::SeqCst);
        let result = child();
        self.0.store(true, Ordering::SeqCst);
        result
    }
}

impl Part {
    fn new(name: &'static str, about: &'static str, text: String) -> Part {
        Part {
            name,
            about,
            command: None,
            text,
        }
    }

    fn printed_by(mut self, command: String) -> Part {
        self.command = Some(command);
        self
    }

    fn finish(mut self, hide: impl Fn(&str) -> String) -> Part {
        let text = hide(end(&self.text));
        self.text = match self.command.take() {
            Some(command) => format!("$ {command}\n{text}"),
            None => text,
        };
        self
    }
}

pub fn run(file: Option<&Path>, message: Option<&str>) -> Result<(), CommandError<'static>> {
    user(geteuid())?;
    let now = Timestamp::now();
    let local = now.to_zoned_datetime(TimeZone::system());
    let id = id();
    let name = format!("rappel-report-{}-{id}", local.strftime("%Y%m%d"));
    let path = file.map_or_else(
        || PathBuf::from(format!("{name}.tar.gz")),
        Path::to_path_buf,
    );
    free(&path)?;
    let asks = io::stdin().is_terminal() && io::stdout().is_terminal();

    crate::print("Collecting what helps to find a problem. Nothing leaves this computer.\n")?;
    let title = format!("report {id} of {}", local.strftime("%Y-%m-%d %H:%M:%S %:z"));
    let collected = collect::collect(&title);
    let private = Private::from_env(&collected.os.names());
    let mut parts = collected.parts;
    if !collected.known.is_empty() {
        let known: String = collected
            .known
            .iter()
            .map(|problem| format!("- {}\n", printable(problem)))
            .collect();
        crate::print(&format!(
            "\nrappel found this, which may be the cause:\n{known}"
        ))?;
    }

    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    let failed = |error| CommandError::WriteFailed { error };
    let interrupts = Interrupts::new();
    if asks && collected.needs_root && agrees(&mut input, &mut output).map_err(failed)? {
        let kernel = interrupts.outlive(collect::kernel_as_root);
        parts.retain(|part| part.name != kernel.name);
        parts.push(kernel);
    }
    let description = match message {
        Some(message) => format!("{message}\n"),
        None if asks => ask(&mut input, &mut output).map_err(failed)?,
        None => "(none)\n".to_owned(),
    };
    let mut parts: Vec<Part> = parts
        .into_iter()
        .map(|part| part.finish(|text| private.hide(text)))
        .collect();
    let description = Part::new("description.txt", "what you wrote", description);
    parts.insert(0, description.finish(printable));
    let show = |part: &Part| interrupts.outlive(|| page(part));
    if !asks {
        list(&parts, &mut output).map_err(failed)?;
    } else if !review(&mut parts, &mut input, &mut output, show).map_err(failed)? {
        return crate::print("rappel wrote no report.\n");
    }

    let time = u64::try_from(now.as_second()).unwrap_or_default();
    if let Err(error) = archive::write(&path, &name, &parts, time) {
        return CommandError::ReportUnwritten { path, error }.into();
    }
    let path = std::path::absolute(&path).unwrap_or(path);
    crate::print(&format!(
        "\nThe report {id} is in {}\n\
         rappel sent it nowhere. For an issue, start with `rappel report --short`, and\n\
         attach this file when the developers of rappel ask for it.\n",
        path.display()
    ))
}

pub fn short() -> Result<(), CommandError<'static>> {
    user(geteuid())?;
    let (os, text) = collect::short();
    crate::print(&Private::from_env(&os.names()).hide(&text))
}

fn user(euid: Uid) -> Result<(), CommandError<'static>> {
    match euid.is_root() {
        true => CommandError::ReportAsRoot.into(),
        false => Ok(()),
    }
}

fn free(path: &Path) -> Result<(), CommandError<'static>> {
    let path = path.to_path_buf();
    if path.symlink_metadata().is_ok() {
        return CommandError::ReportExists { path }.into();
    }
    if path.as_os_str().as_bytes().ends_with(b"/") {
        let error = ErrorKind::IsADirectory.into();
        return CommandError::ReportUnwritten { path, error }.into();
    }
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    match access(dir.join("."), Access::WRITE_OK | Access::EXEC_OK) {
        Ok(()) => Ok(()),
        Err(error) => CommandError::ReportUnwritten {
            path,
            error: error.into(),
        }
        .into(),
    }
}

fn id() -> String {
    let mut bytes = [0; 2];
    let _ = getrandom(&mut bytes, GetRandomFlags::empty());
    format!("{:04x}", u16::from_ne_bytes(bytes))
}

fn end(text: &str) -> &str {
    let from = text.ceil_char_boundary(text.len().saturating_sub(SIZE));
    match (from, text[from..].split_once('\n')) {
        (1.., Some((_, rest))) => rest,
        _ => &text[from..],
    }
}

fn agrees(input: &mut impl BufRead, output: &mut impl Write) -> io::Result<bool> {
    write!(
        output,
        "\nrappel cannot read the log of the kernel, which may show a problem of the GPU.\n\
         This command reads it as root:\n\n  {}\n\nRun it? [y/N] ",
        collect::kernel_command()
    )?;
    output.flush()?;
    let answer = line(input).unwrap_or_default().to_lowercase();
    Ok(["y", "yes"].contains(&answer.as_str()))
}

fn ask(input: &mut impl BufRead, output: &mut impl Write) -> io::Result<String> {
    let mut text = String::new();
    writeln!(output, "\nAn empty line ends an answer.")?;
    for question in QUESTIONS {
        writeln!(output, "\n{question}")?;
        text += &format!("{question}\n");
        loop {
            write!(output, "> ")?;
            output.flush()?;
            match line(input) {
                Some(line) if !line.is_empty() => text += &format!("{line}\n"),
                _ => break,
            }
        }
        text.push('\n');
    }
    Ok(text)
}

fn review(
    parts: &mut Vec<Part>,
    input: &mut impl BufRead,
    output: &mut impl Write,
    mut show: impl FnMut(&Part),
) -> io::Result<bool> {
    writeln!(
        output,
        "\nAnyone can read a file in a public issue, so look at the files first, and\n\
         leave out what nobody else may see."
    )?;
    loop {
        list(parts, output)?;
        write!(
            output,
            "\nA number shows a file, and -2 leaves out file 2.\n\
             w writes the report, and q stops without one.\n> "
        )?;
        output.flush()?;
        let Some(line) = line(input) else {
            writeln!(output)?;
            return Ok(false);
        };
        match choice(&line, parts.len()) {
            Choice::Write => return Ok(true),
            Choice::Stop => return Ok(false),
            Choice::Show(at) => show(&parts[at]),
            Choice::Drop(at) => {
                parts.remove(at);
            }
            Choice::Unknown => writeln!(output, "\n{line:?} is none of these.")?,
        }
    }
}

fn choice(line: &str, count: usize) -> Choice {
    let at = |number: &str| {
        let number: usize = number.trim().parse().ok()?;
        number.checked_sub(1).filter(|at| *at < count)
    };
    match line {
        "w" | "W" => Choice::Write,
        "q" | "Q" => Choice::Stop,
        _ => match line.strip_prefix('-') {
            Some(number) => at(number).map_or(Choice::Unknown, Choice::Drop),
            None => at(line).map_or(Choice::Unknown, Choice::Show),
        },
    }
}

fn list(parts: &[Part], output: &mut impl Write) -> io::Result<()> {
    writeln!(output, "\nThe report holds:\n")?;
    for (at, part) in parts.iter().enumerate() {
        writeln!(
            output,
            "{:>4}  {:<16} {:>7.1} KiB  {}",
            at + 1,
            part.name,
            part.text.len() as f64 / 1024.0,
            part.about
        )?;
    }
    Ok(())
}

fn page(part: &Part) {
    let pager = env::var("PAGER").ok().filter(|pager| !pager.is_empty());
    let shown = Command::new("sh")
        .args(["-c", pager.as_deref().unwrap_or(PAGER)])
        .stdin(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(part.text.as_bytes());
            }
            child.wait()
        });
    let runs = |status: ExitStatus| status.code().is_none_or(|code| !NOT_RUN.contains(&code));
    if !shown.is_ok_and(runs) {
        let _ = crate::print(&part.text);
    }
}

fn line(input: &mut impl BufRead) -> Option<String> {
    let mut bytes = Vec::new();
    match input.read_until(b'\n', &mut bytes) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(String::from_utf8_lossy(&bytes).trim().to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::symlink};

    use super::*;

    fn parts() -> Vec<Part> {
        ["one.txt", "two.txt", "three.txt"]
            .map(|name| Part::new(name, "about it", format!("text of {name}\n")))
            .into()
    }

    fn names(parts: &[Part]) -> Vec<&str> {
        parts.iter().map(|part| part.name).collect()
    }

    // Exercises who may run rappel report.
    // Simulates root, as sudo gives, and a user.
    #[test]
    fn refuses_root() {
        // Root gets the error, and the user goes on.
        let refused = user(Uid::ROOT);
        assert!(matches!(refused, Err(CommandError::ReportAsRoot)));
        assert!(user(Uid::from_raw(1000)).is_ok());
    }

    // Exercises Ctrl-C while the pager or sudo has the terminal.
    // Simulates the signal, which the terminal sends to rappel as well.
    #[test]
    fn outlives_an_interrupt_of_its_child() {
        let interrupts = Interrupts::new();
        // rappel goes on with what the child gives, and the next signal ends
        // it again.
        let given = interrupts.outlive(|| signal_hook::low_level::raise(SIGINT).map(|()| 7));
        assert_eq!(given.unwrap(), 7);
        assert!(interrupts.0.load(Ordering::SeqCst));
    }

    // Exercises the check of the place for the report, which comes before
    // the questions.
    // Simulates a free name, a name that a file, a directory and a broken
    // link have, a directory that is not there, a file in its place, and a
    // new name that can only be a directory.
    #[test]
    fn checks_the_place_before_it_asks() {
        let dir = env::temp_dir().join(format!("rappel-report-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("dir")).unwrap();
        fs::write(dir.join("file"), "kept").unwrap();
        symlink("nowhere", dir.join("link")).unwrap();
        // A free name passes, and the check leaves nothing behind.
        assert!(free(&dir.join("new.tar.gz")).is_ok());
        assert!(!dir.join("new.tar.gz").exists());
        // Whatever has the name stays.
        for name in ["file", "dir", "link"] {
            let taken = free(&dir.join(name));
            assert!(
                matches!(taken, Err(CommandError::ReportExists { .. })),
                "{name}: {taken:?}"
            );
        }
        // A place that cannot take a file is an error, which names it.
        for name in ["missing/new.tar.gz", "file/new.tar.gz", "new/"] {
            let refused = free(&dir.join(name));
            assert!(
                matches!(refused, Err(CommandError::ReportUnwritten { .. })),
                "{name}: {refused:?}"
            );
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the questions of rappel report.
    // Simulates a user who answers the first with two lines, skips the
    // second, and ends the input at the third, with a byte that is not
    // UTF-8.
    #[test]
    fn takes_answers_of_several_lines() {
        // Each answer stands below its question, the skipped one empty.
        let mut input = &b"It hangs.\nFor 10 s.\n\n\nOnce a d\xffay.\n"[..];
        let mut output = Vec::new();
        assert_eq!(
            ask(&mut input, &mut output).unwrap(),
            "What happened?\nIt hangs.\nFor 10 s.\n\n\
             What did you expect instead?\n\n\
             When does it happen, and how often?\nOnce a d\u{fffd}ay.\n\n"
        );
    }

    // Exercises the question before rappel runs sudo.
    // Simulates a user who agrees, one who only presses Enter, and one who
    // ends the input.
    #[test]
    fn runs_sudo_after_a_yes_alone() {
        let agreed = |mut answer: &[u8]| {
            let mut output = Vec::new();
            let agreed = agrees(&mut answer, &mut output).unwrap();
            // The question shows the whole command.
            let asked = String::from_utf8(output).unwrap();
            assert!(asked.contains("  sudo journalctl -k "), "{asked}");
            agreed
        };
        assert!(agreed(b"y\n"));
        assert!(agreed(b"Yes\n"));
        assert!(!agreed(b"\n"));
        assert!(!agreed(b""));
    }

    // Exercises the look at the files before rappel writes the report.
    // Simulates a user who pressed Enter too early, reads the second file,
    // leaves it out, types a number that is gone, and writes the report.
    #[test]
    fn shows_and_leaves_out_files() {
        let mut parts = parts();
        let mut input = &b"\n2\n-2\n3\nw\n"[..];
        let mut output = Vec::new();
        let mut shown = Vec::new();
        let writes = review(&mut parts, &mut input, &mut output, |part| {
            shown.push(part.name);
        });
        // The empty line wrote nothing, so the file could still go.
        assert!(writes.unwrap());
        assert_eq!(shown, ["two.txt"]);
        assert_eq!(names(&parts), ["one.txt", "three.txt"]);
        // The number that is gone gets an answer.
        let said = String::from_utf8(output).unwrap();
        assert!(said.contains("\"3\" is none of these."), "{said}");
    }

    // Exercises the ways out of rappel report without a file.
    // Simulates a user who types q, and one who ends the input.
    #[test]
    fn stops_without_a_report() {
        for mut input in [&b"q\n"[..], &b""[..]] {
            // Neither of them writes the report.
            let mut parts = parts();
            let writes = review(&mut parts, &mut input, &mut Vec::new(), |_| {});
            assert!(!writes.unwrap());
        }
    }

    // Exercises what a line means while rappel shows the files.
    // Simulates the letters, the numbers of the first and the last of three
    // files, an empty line, and numbers and words that name none.
    #[test]
    fn reads_the_choice_of_the_user() {
        // A letter ends the questions, and a number names a file.
        assert_eq!(choice("w", 3), Choice::Write);
        assert_eq!(choice("q", 3), Choice::Stop);
        assert_eq!(choice("1", 3), Choice::Show(0));
        assert_eq!(choice("-3", 3), Choice::Drop(2));
        // Anything else does nothing.
        for line in ["", "0", "4", "-0", "-4", "--1", "two", "-"] {
            assert_eq!(choice(line, 3), Choice::Unknown, "{line}");
        }
    }

    // Exercises the limit on the size of a file in the report.
    // Simulates a short log, and one over the limit with a character of two
    // bytes at the cut, which comes from a command.
    #[test]
    fn keeps_the_end_of_a_long_text() {
        assert_eq!(end("one\ntwo\n"), "one\ntwo\n");
        // The cut falls inside a line, which goes as a whole.
        let long = format!("\u{e4}{}\nlast\n", "x".repeat(SIZE - 7));
        assert_eq!(long.len(), SIZE + 1);
        assert_eq!(end(&long), "last\n");
        // The command above the log stays.
        let part = Part::new("log.txt", "the log", long).printed_by("journalctl -k".to_owned());
        assert_eq!(part.finish(str::to_owned).text, "$ journalctl -k\nlast\n");
    }
}
