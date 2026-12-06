# Priority filter and an in-progress answer draft

On 2026-12-06, the opt-in tmux test added on top of `a4759b0` applied a
maximum-1 filter and began a custom answer for a low-priority decision. A second
client raised that decision's importance above the threshold. The terminal
showed that the original request was no longer on the page and retained the
exact draft. Neither decision had an answer before explicit submission. Enter
then submitted the retained text to the original decision; the other decision
remained unanswered. The test used local tmux, loopback and a disposable
service database.

`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`
passed all six tmux tests. `cargo test --locked -- --test-threads=1` passed 94
unit and 44 integration tests, with six paging tests and the separate old-service
test ignored in that standard run. This is one priority-change and draft
scenario, not exhaustive concurrent changes, a physical terminal, remote use,
or representative operator acceptance. Python terminal and skill smokes remain
blocked before startup by socket EPERM in this execution environment. L-05.2 /
T-124 remains OPEN pending a full criterion audit and remaining acceptance.
