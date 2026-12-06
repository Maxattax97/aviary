# Priority filter criterion evidence checkpoint

On 2026-12-06, at code revision
`1ec23320fb342b8acd7eaf5a1b487849cebc7b8c`, the worktree had pre-existing
staged and unstaged documentation changes. The code and test paths used below
were unchanged from that revision. On Linux 7.3.4-202 Nobara x86_64, Rust
1.90.0 and tmux 3.8, these commands passed:

- `cargo test --locked filtered_grouped_queue -- --test-threads=1`: two service
  tests covering effective priority, duplicate representatives, invalid input,
  unchanged ordinary queue reads and filtered paging.
- `cargo test --locked --test paging_terminal -- --ignored --test-threads=1`:
  six local tmux tests, including mixed-priority selection and clearing, empty
  and paged filtered views, one paused-service refresh scenario, one live
  priority change and one retained answer draft.

These are bounded local tests. The earlier
[old-service check](priority-filter-old-service-local.md) covers one older
binary; the [draft check](priority-filter-draft-local.md) describes its single
mutation case. The Python terminal and skill smokes remain blocked before
service startup by socket EPERM in the execution environment. They do not
establish representative operator acceptance, every response ordering, a
physical terminal, remote behavior, or arbitrary concurrent mutation.

SYS-115 / T-124 requires applying a low-priority filter in a mixed queue,
inspecting matching work, clearing the filter, and verifying stored priority and
queue position are unchanged. The local cases exercise these elements, but the
complete criterion inventory and representative acceptance have not been
approved or completed. L-05.2 remains OPEN. Scope paths in the structured
register include the dirty acceptance documents, so a freshness check must not
mistake this checkpoint for clean-revision certification.
