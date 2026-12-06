# Inbox waiter and unrelated group

On 2026-12-06, `inbox_wait_ignores_unrelated_group_and_receives_eligible_group`
was added on top of `2014b95`. A local service has two channels: one includes
participant `b`, and the other does not. A fresh `wait-inbox` process for `b`
remained running after an unrelated group message was retained and another was
submitted, then returned the ID and body of an eligible group message. The
observations use 250 ms intervals; they do not synchronize on subscription
establishment or prove behavior for all timings. The separately recorded
subscription-boundary test covers a controlled initial-read race.

`cargo test --locked -- --test-threads=1` passed 93 unit and 42 integration
tests; three opt-in tmux tests were ignored in that run. This is local process
and loopback evidence, not representative-agent, remote or OS-crash evidence.
P-10.1 / T-096 remains open pending its full criterion audit and remaining
acceptance.
