# Notice dismissal recovery: local verification

On 2026-12-06, an isolated archive of commit
`2cb93bbc7f53765c0743a2c8ee49dfafb9a90243` plus the notice recovery changes to
`docs/cli.md`, `skills/aviary/SKILL.md`, and `tests/slice.rs` was tested on
Linux. `cargo test --locked -- --test-threads=1` passed 87 unit and 41
integration tests; the separately opt-in tmux paging test was ignored. The
notice recovery test submitted four large notices with a shared activity,
dismissed the target while no agent was reading, restarted the service,
reordered other notices, then used a fresh CLI to retrieve the target as the
first notice-rooted outcome. It also followed multiple notice-list pages and
verified the retained dismissal and agent label. The existing notice test
checks false before dismissal and true after restart through paged reads.

`python3 tests/skill_smoke.py` failed before service startup because Python
socket creation returned EPERM in the execution sandbox. The local test does
not prove representative agent behavior, arbitrary concurrent mutation,
two-machine operation, or OS-crash durability. L-20.3 / T-137 remains open
pending its complete criterion audit and relevant acceptance evidence.
