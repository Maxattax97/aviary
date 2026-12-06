# Priority filter and a live priority change

On 2026-12-06, the opt-in tmux priority-filter test was extended on top of
`54ec597`. While a maximum-1 filter showed the eligible member of a duplicate
group, the test changed that member's explicit importance to 5 through a second
client and observed the filtered view become empty. It cleared the override,
observed the original member return, then cleared the filter. The original
queue IDs, effective priorities and positions matched after clearing the
override; answers remained unset. Queue versions may change because the test
explicitly changes and clears an override.

`cargo test --locked --test paging_terminal -- --ignored --test-threads=1`
passed five tmux tests. `cargo test --locked -- --test-threads=1` passed 94 unit
and 44 integration tests, with the opt-in terminal tests ignored. This is one
local live-mutation scenario, not exhaustive concurrency, an editing-draft
race, a physical terminal, remote use or representative operator acceptance.
The Python terminal and skill smokes remain blocked before startup by socket
EPERM. L-05.2 / T-124 remains OPEN pending full criterion review and remaining
acceptance.
