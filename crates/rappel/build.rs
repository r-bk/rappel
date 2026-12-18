use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const EPOCH_VAR: &str = "SOURCE_DATE_EPOCH";
const SHA_CHARS: usize = 10;

fn main() -> Result<(), tighterror_build::errors::TbError> {
    let root = env::var_os("CARGO_MANIFEST_DIR").map(|dir| {
        let root = PathBuf::from(dir).join("../..");
        fs::canonicalize(&root).unwrap_or(root)
    });
    version(root.as_deref());
    tighterror_build::build()
}

fn version(root: Option<&Path>) {
    let license = root
        .map(|root| root.join("LICENSE-MIT"))
        .filter(|license| license.exists());
    if let Some(license) = &license {
        println!("cargo:rerun-if-changed={}", license.display());
    }
    let copyright = license
        .and_then(|license| fs::read_to_string(license).ok())
        .and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("Copyright"))
                .map(str::to_owned)
        })
        .unwrap_or_default();
    println!("cargo:rustc-env=RAPPEL_COPYRIGHT={copyright}");
    println!("cargo:rerun-if-env-changed={EPOCH_VAR}");
    let built = env::var(EPOCH_VAR)
        .ok()
        .and_then(|epoch| epoch.parse::<u64>().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs())
        });
    println!("cargo:rustc-env=RAPPEL_BUILT={built}");
    if let Some(commit) = root.and_then(commit) {
        println!("cargo:rustc-env=RAPPEL_COMMIT={commit}");
    }
}

fn commit(root: &Path) -> Option<String> {
    let top = PathBuf::from(git(root, &["rev-parse", "--show-toplevel"])?);
    if fs::canonicalize(top).ok()? != root {
        return None;
    }
    for path in watched(root) {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let sha: String = git(root, &["rev-parse", "HEAD"])?
        .chars()
        .take(SHA_CHARS)
        .collect();
    let clean = git(root, &["status", "--porcelain"]).is_some_and(|status| status.is_empty());
    Some(match clean {
        true => sha,
        false => format!("{sha}-dirty"),
    })
}

fn watched(root: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = ["HEAD", "index", "packed-refs"]
        .into_iter()
        .filter_map(|name| git_path(root, name))
        .collect();
    if let Some(head) = git(root, &["symbolic-ref", "-q", "HEAD"]) {
        paths.extend(git_path(root, &head));
    }
    let files = git(
        root,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )
    .unwrap_or_default();
    paths.extend(
        files
            .split('\0')
            .filter(|file| !file.is_empty())
            .map(|file| root.join(file)),
    );
    paths.retain(|path| path.exists());
    paths
}

fn git_path(root: &Path, name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(git(root, &["rev-parse", "--git-path", name])?);
    Some(match path.is_absolute() {
        true => path,
        false => root.join(path),
    })
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim_end().to_owned())
}
