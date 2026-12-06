# Live last-page scan cancellation

On 2026-12-06, the tmux paging test was extended on top of commit
`7c94cadd80649d8da8e2e4fdb36192f2354ebfc8`. For search and shared work, the
test stops its disposable service process, starts the last-page scan, observes
the in-progress message, sends a cancelling key, resumes the service, and
observes the first page again. `cargo test --locked --test paging_terminal --
--ignored --test-threads=1` passed all three paging tests. `cargo test --locked
-- --test-threads=1` passed 93 unit and 41 integration tests; its three tmux
checks are opt-in and were ignored in that standard run.

This is local tmux and process-stop evidence for one key cancellation path in
two views. It does not exercise independent-work cancellation, bracketed paste
or mouse delivery in a live terminal, concurrent mutation, physical terminals,
remote behavior, OS crashes or representative operators. The Python terminal
and skill smoke tests remain blocked by socket EPERM in this environment.
P-16.5 / T-149 remains open pending its full criterion audit and remaining
acceptance.
