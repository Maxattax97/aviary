# Running build identities: local evidence (2026-12-05)

On Linux with loopback, the product and test sources in this increment passed
`cargo test --locked -- --test-threads=1` (79 unit and 40 integration tests),
`cargo fmt --package aviary -- --check`, `python3 tests/terminal_pty.py`, and
`python3 tests/skill_smoke.py`. The Rust tests check revision validation,
unknown and invalid values, and a matching running client and service.

For `python3 tests/build_identity_running.py`, this source was built twice with
40-character synthetic `a` and `b` values for `AVIARY_SOURCE_REVISION`. The
separately running client and service reported those distinct labels in the CLI
and an isolated tmux overview. The same client reported an unknown service build
when connected to the older local service built from the previous notice-ordering
increment. The test passed for both cases. Synthetic labels test reporting only;
they do not establish executable provenance or identify a clean source revision.

These checks do not establish representative operator acceptance or support on
other platforms. P-16.6 remains OPEN pending criterion-level evidence audit and
representative acceptance.
