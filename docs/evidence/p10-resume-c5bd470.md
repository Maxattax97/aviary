# P-10.2 local message-resume check

The clean-checkout run recorded in [P-10.1 evidence](p10-wait-c5bd470.md)
also exercised SYS-088 / T-097 at commit
`c5bd470b054a4c85c3f8617e696f768daa3e1daa`:

- `python3 tests/wait_inbox.py` passed ordered replay from supplied message-ID
  positions, exclusion of unrelated direct traffic, a waiter disconnected by a
  service-process stop, and fresh waiters recovering messages after service
  restart. Reusing a position replayed the same eligible message.
- `python3 tests/wait_inbox_boundary.py` passed a controlled message arrival
  between initial durable read and subscription acknowledgment, followed by
  recovery after the subscription was released.

The tests supplied saved cursor values to fresh client processes; they did not
test a particular agent's persistence of its processed cursor. The service was
unavailable during its process stop, so the tests did not submit while it was
stopped. These are local Linux loopback and process-restart results, not
cross-machine, representative-agent, or OS-crash evidence. P-10.2 remains open
pending its complete criterion inventory and broader acceptance review.
