# P-01 bounded queue and stale swaps, 2026-12-11

On Linux 7.3.4 Nobara x86_64 and Python 3.14.8 over local loopback,
`tests/queue_bounded_criteria.py` passed against revision
`83833d024eaf2cc1113706d1566a28148836b16d` with the accompanying test.
It submits nine retained requests with mixed priorities and enough context to
require multiple bounded responses, reconstructs exact IDs and importance in
FIFO order within priority, then confirms an answered-item stale swap and a
fresh-version unequal-priority swap both fail without changing other queue
positions or versions.

`python3 tests/decision_queue.py` passed FIFO ties, nonadjacent swap, identical
retry, conflicting identity, stale version, deferred event, rollback, restart
and a synthetic legacy fixture. `python3 tests/queue_races.py` passed competing
swaps, duplicate deferrals, swap/deferral and answer/deferral races and restart;
the observed run had four outcomes in each answer/deferral order. These local
results are not remote, representative operator or OS-crash evidence. P-01
remains OPEN pending its V1-02 prerequisite and full acceptance review.
