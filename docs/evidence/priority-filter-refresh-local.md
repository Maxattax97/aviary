# Priority filter refresh and empty-result check

On 2026-12-06, the opt-in terminal test was extended on top of
`15b97a8`. In addition to the mixed-priority group scenario, it applied a
threshold with no matching decisions and observed the empty view, then cleared
it. It stopped the disposable service, selected a filter while a refresh was
pending, cleared the filter before resuming the service, and observed the
unfiltered representative after recovery. The test does not instrument the
service to prove exactly when the earlier request was dispatched; this is one
local response-order scenario, not exhaustive race verification.

`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`
passed all four tmux tests. `cargo test --locked -- --test-threads=1` passed 94
unit and 44 integration tests, with those four tmux tests ignored in the normal
run. Old-service compatibility, paged filtered terminal results, concurrent
mutations and representative operator acceptance remain open. Python terminal
and skill smoke tests remain blocked before startup by socket EPERM in this
execution environment. L-05.2 / T-124 remains OPEN.
