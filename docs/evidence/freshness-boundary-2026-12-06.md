# P-13.3 controlled freshness check, 2026-12-06

At 22:05 UTC `cargo test --locked` passed on the dirty checkout based on
`6150b5ca51acf9361eb732141e4c8907754fe41f`. Its 94 passing unit tests included
`client::tests::freshness_boundary_and_unknown_clock_are_explicit`; 45
integration tests also passed and seven tmux-dependent tests were ignored.
Linux 7.3.4 Nobara x86_64 and rustc 1.90.0 were used. The source and build
inputs declared in the register were unchanged from that revision; the backlog
and other files were dirty. This unit test supplies controlled timestamps and
checks fresh, exact stale threshold, missing clock/report and future report.
It does not exercise a live terminal or establish synchronized clocks, remote
operation, representative acceptance or all SYS-099 criteria. P-13.3 remains
OPEN.
