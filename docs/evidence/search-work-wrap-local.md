# Search and work list wrapping: local verification

On 2026-12-06, an isolated archive of
`06b064108ba40ce7d1bcb752e7e298683ed9a36a` plus the search and work wrapping
changes to `src/client.rs` and `tests/paging_terminal.rs` was built and tested
on Linux. `cargo test --locked -- --test-threads=1` passed 93 unit and 41
integration tests; the three opt-in tmux tests were ignored in that run.
`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`
then passed all three queue, search and work terminal tests. Search covered 27
matching decisions across cursor pages and checked no answers were submitted.
Shared and independent work each used 101 items and checked the selected item
and matching detail at both wrap boundaries.

Up from the first page uses a bounded last-page scan. Key, mouse and paste
input cancel it, as do change hints; the cancelling input is consumed. Search
pages and work pages are independent snapshots, and work responses carry an
epoch to reject stale reads. The state tests cover cancellation and stale work
responses, but these tmux tests do not exercise cancellation with a read in
flight or concurrent mutation. The design does not guarantee a consistent
snapshot across pages.

Both `python3 tests/terminal_pty.py` and `python3 tests/skill_smoke.py` failed
before service startup because Python socket creation returned EPERM in the
execution sandbox. The result is local tmux/process evidence, not a physical
terminal, remote, OS-crash or representative operator result. T-149 / P-16.5
remains open pending its full criterion audit and remaining acceptance.
