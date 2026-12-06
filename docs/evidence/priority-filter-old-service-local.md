# Priority filter with a pre-filter service

On 2026-12-06, `cargo test --locked --test old_filter_terminal -- --ignored
--test-threads=1` passed using the current client on a local tmux session and a
separately built pre-filter service. The test created a high-priority decision,
selected a lower threshold, observed a refresh error without the unfiltered
decision remaining visible, cleared the filter, and observed the original
unanswered decision again. The fixture used a disposable database and loopback.

The old binary SHA-256 was
`5c09378fe1b3433459e9c144f5a6d4c709f82c54cce701226d5f3f3f95c4d49a`.
It was built in the earlier isolated archive of commit `06b0641`, with only the
then-uncommitted terminal client source substituted; its protocol, storage,
queue and network source files were checked against `06b0641` and matched.
Its protocol source has no filtered queue operation. This establishes the
observed behavior for that one local binary, not every older release.

To repeat, build a pre-filter Aviary binary separately and set
`AVIARY_TEST_OLD_SERVICE` to its path, or place it at
`target/debug/aviary-pre-filter-service`, then run the command above. The
standard `cargo test --locked -- --test-threads=1` passed 94 unit and 44
integration tests; this and the four paging tmux tests are opt-in and ignored
in that run. L-05.2 / T-124 remains open for paged terminal filtering, broader
failure and mutation cases, full criterion review and representative operator
acceptance. Python terminal and skill smoke tests remain blocked by socket
EPERM in the scheduled execution environment.
