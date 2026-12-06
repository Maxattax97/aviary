# Primary queue wrapping: local evidence (2026-12-05)

On Linux with loopback, this increment passed `cargo test --locked -- --test-threads=1`
(86 unit and 40 integration tests; one explicit tmux test ignored in that run),
`cargo fmt --package aviary -- --check`, and the explicitly invoked
`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`.
The local terminal, skill, decision-queue and page-shift draft Python checks
also passed.

Key-handler tests cover decision, inbox and notice boundary selection, previews,
reverse scans, cancellation, read failure and the traversal limit. The isolated
tmux test crosses real decision queue pages from first to last and back without
answering. Pages are independent snapshots; these checks do not establish every
race, physical-terminal behavior or representative operator acceptance. The
first isolated patch placed reverse handling in the wrong branches and failed
three unit tests; the branches were corrected and the full rerun passed. The
first draft check also exposed a wide-character error in its test terminal;
after correcting that fixture, it and the smoke checks passed.

P-16.5 remains OPEN: grouped, search and work lists and broader acceptance still
need verification at the relevant revision.
