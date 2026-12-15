use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=AUDIOTOP_BUILD_VERSION");

    let version = env::var("AUDIOTOP_BUILD_VERSION")
        .ok()
        .filter(|version| !version.is_empty() && !version.chars().any(char::is_control))
        .or_else(git_version)
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").expect("Cargo provides package version"));

    println!("cargo:rustc-env=AUDIOTOP_VERSION={version}");
}

fn git_version() -> Option<String> {
    // Source archives may be unpacked inside an unrelated Git repository.
    if !Path::new(".git").exists() {
        return None;
    }

    watch_git_path("HEAD", false);
    watch_git_path("packed-refs", false);
    if let Some(reference) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watch_git_path(&reference, true);
    }
    git(&["rev-parse", "--short=12", "HEAD"])
}

fn watch_git_path(reference: &str, watch_parent: bool) {
    if let Some(path) = git(&["rev-parse", "--git-path", reference]) {
        let path = Path::new(&path);
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        } else if watch_parent {
            if let Some(parent) = path.parent().filter(|parent| parent.exists()) {
                println!("cargo:rerun-if-changed={}", parent.display());
            }
        }
    }
}

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8(output.stdout).ok()?;
    Some(value.trim().to_string()).filter(|value| !value.is_empty())
}
