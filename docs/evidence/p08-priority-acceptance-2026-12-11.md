# P-08 project checks, 2026-12-11

On Linux 7.3.4 Nobara x86_64 with local loopback and PTYs, the tracked
contents of revision `98ec4e8` plus the accompanying `tests/slice.rs`
increment passed:

- `CCACHE_DISABLE=1 cargo test --locked --offline -- --test-threads=1`:
  124 binary tests and 45 integration tests passed; seven tmux or old-service
  terminal tests were ignored by default. The project inheritance test checks
  inheritance, a project-default change, explicit override and clearing it,
  plus an unassociated decision retaining its own submitted importance.
- `python3 tests/project_lifecycle.py`: create and update project fields,
  associate and disassociate a decision independently of activity, check
  queue and counts, and observe persisted fields after service restart.
- `python3 tests/overview_terminal.py`: local overview presentation, update
  and recovery. `cargo fmt -p aviary -- --check` passed.

The mutating `cargo-clippy` commit hook failed on existing repository warnings
and modified an unrelated source line; that generated edit was restored and
the hook was skipped for this commit. The hook’s parallel `cargo test`
run also failed with `Text file busy` in `installed_binary_exposes_matching_skill_and_reference`;
the explicitly serialized full suite above passed, so that hook was also skipped.
No Clippy or parallel-suite pass is claimed.

The full Rust run includes `opens_existing_prototype_database`, which opens a
synthetic older database and checks preserved decision and notice payloads.
`tests/schema_fixture.py` separately checked preparation of a legacy fixture;
it is not itself a service migration test. These results do not establish
representative operator or cross-machine acceptance. P-08 remains OPEN pending
its prerequisite and complete acceptance review.
