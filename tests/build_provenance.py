#!/usr/bin/env python3
"""Exercise Cargo provenance invalidation in disposable repositories."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent


def run(*args, cwd, env=None):
    return subprocess.run(args, cwd=cwd, env=env, text=True, capture_output=True, check=True).stdout.strip()


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-provenance-") as directory:
        root = Path(directory)
        repo = root / "repo"
        repo.mkdir()
        (repo / "src").mkdir()
        shutil.copy(ROOT / "build.rs", repo / "build.rs")
        (repo / "Cargo.toml").write_text('[package]\nname="provenance-fixture"\nversion="0.1.0"\nedition="2021"\n')
        (repo / "src/main.rs").write_text('fn main() { println!("{} {}", option_env!("AVIARY_BUILD_REVISION").filter(|v| !v.is_empty()).unwrap_or("unknown"), option_env!("AVIARY_BUILD_STATE").filter(|v| !v.is_empty()).unwrap_or("unknown")); }\n')
        (repo / ".gitignore").write_text('/target\n')
        run("git", "init", "-q", cwd=repo)
        run("git", "config", "user.name", "Aviary test", cwd=repo)
        run("git", "config", "user.email", "aviary-test@example.invalid", cwd=repo)
        run("cargo", "generate-lockfile", "--offline", cwd=repo)
        run("git", "add", ".", cwd=repo)
        run("git", "commit", "-qm", "first", cwd=repo)
        env = dict(os.environ, CARGO_TARGET_DIR=str(root / "target"))
        env.pop("AVIARY_SOURCE_REVISION", None)
        env["AVIARY_BUILD_REVISION"] = "a" * 40
        env["AVIARY_BUILD_STATE"] = "clean"
        env["GIT_DIR"] = str(root / "not-a-repository")
        def build(path, release=False):
            run("cargo", "build", "--offline", *( ["--release"] if release else []), cwd=path, env=env)
            return run(str(root / "target" / ("release" if release else "debug") / "provenance-fixture"), cwd=path)
        first = run("git", "rev-parse", "HEAD", cwd=repo)
        assert build(repo) == f"{first} clean"
        (repo / "untracked.txt").write_text("changed")
        assert build(repo) == f"{first} dirty"
        (repo / "untracked.txt").unlink()
        assert build(repo) == f"{first} clean"
        (repo / "note.txt").write_text("next commit")
        run("git", "add", "note.txt", cwd=repo)
        run("git", "commit", "-qm", "second", cwd=repo)
        second = run("git", "rev-parse", "HEAD", cwd=repo)
        assert second != first and build(repo) == f"{second} clean"
        assert build(repo, release=True) == f"{second} clean"
        exported = repo / "exported"
        exported.mkdir()
        shutil.copy(repo / "Cargo.toml", exported / "Cargo.toml")
        shutil.copy(repo / "build.rs", exported / "build.rs")
        shutil.copytree(repo / "src", exported / "src")
        assert build(exported) == "unknown unknown"
    print("Git provenance tracks dirty state, rebuilds, release and exported source")


if __name__ == "__main__":
    main()
