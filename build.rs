//! Embed a snapshot of the checkout's Git provenance in each build.
use std::{env, path::PathBuf, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command
        .args(args)
        .current_dir(env::var_os("CARGO_MANIFEST_DIR")?);
    // Do not let a caller redirect Git to another repository or index.
    for (name, _) in env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn main() {
    // A missing dependency makes Cargo rerun this inexpensive provenance check
    // on every build, including branch switches and untracked file changes.
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo supplies OUT_DIR"));
    println!(
        "cargo:rerun-if-changed={}",
        out.join("aviary-provenance-refresh").display()
    );
    let root = git(&["rev-parse", "--show-toplevel"])
        .and_then(|value| std::fs::canonicalize(value.trim()).ok());
    let manifest_root =
        env::var_os("CARGO_MANIFEST_DIR").and_then(|value| std::fs::canonicalize(value).ok());
    let revision = root
        .filter(|root| Some(root) == manifest_root.as_ref())
        .and_then(|_| git(&["rev-parse", "--verify", "HEAD"]))
        .map(|value| value.trim().to_owned())
        .filter(|value| {
            matches!(value.len(), 40 | 64) && value.bytes().all(|b| b.is_ascii_hexdigit())
        });
    let state = revision
        .as_ref()
        .and_then(|_| git(&["status", "--porcelain=v1", "--untracked-files=normal"]))
        .map_or(
            "unknown",
            |status| if status.is_empty() { "clean" } else { "dirty" },
        );
    // Always override inherited variables, including when provenance is unknown.
    println!(
        "cargo:rustc-env=AVIARY_BUILD_REVISION={}",
        revision.as_deref().unwrap_or("")
    );
    println!("cargo:rustc-env=AVIARY_BUILD_STATE={state}");
}
