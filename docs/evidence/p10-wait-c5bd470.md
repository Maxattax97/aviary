# P-10.1 local message-wait check

On 2026-12-05, a clean checkout of commit
`c5bd470b054a4c85c3f8617e696f768daa3e1daa` was built with
`cargo build --locked --bins`. On Linux 7.3.4-202.nobara.fc44.x86_64,
Rust/Cargo 1.90.0 and Python 3.14.8, with local loopback access and a
system libzmq available to the Python test client, these commands passed:

```text
python3 tests/wait_inbox.py
Recipient wait, group routing, cursor replay and service restart passed
python3 tests/wait_inbox_boundary.py
Idle read count and read-before-subscription race passed
```

For SYS-087 / T-096, the first test starts a waiter, sends unrelated traffic
and checks it remains waiting, then checks direct delivery; a second waiter
checks a live group delivery. The boundary test counts reads through a proxy:
it holds a subscription acknowledgment, checks no further read during the
1.2-second hold, releases an arrival between the read and subscription, then
observes another subscribed idle interval without periodic inbox reads. The
test covers those fixed observation periods, not every possible timing.

These checks use processes on one Linux host and disposable databases. They do
not establish cross-machine operation, the supported platform matrix,
representative agent behavior, or OS-crash durability. P-10.1 remains open
while its broader acceptance and criterion inventory are reviewed.
