# Priority-filter terminal paging

On 2026-12-06, the opt-in tmux test added on top of `4516373` submitted one
high-priority and three lower-priority decisions with enough retained context to
span filtered response pages. It applied a maximum of 1, wrapped from the first
matching decision to the last and back, cleared the filter, and observed the
high-priority decision again. It compared the ordinary queue before and after
and checked that all decisions remained unanswered. The fixture was stable and
used local tmux, loopback and a disposable service database.

`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`
passed all five tmux tests. `cargo test --locked -- --test-threads=1` passed 94
unit and 44 integration tests; five paging tests and the separate old-service
test were ignored in the standard run. The case does not cover arbitrary
concurrent changes, physical terminals, remote use or representative operator
acceptance. The Python terminal and skill smoke tests remain blocked before
service startup by socket EPERM in this execution environment. L-05.2 / T-124
remains OPEN pending the full criterion audit and remaining acceptance.
