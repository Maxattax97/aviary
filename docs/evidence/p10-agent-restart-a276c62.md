# P-10.2 agent-process restart check

On 2026-12-05, an isolated checkout of commit
`a276c62723c2a96f0a4fd4391380f436500d7aa0` was built with
`cargo build --locked --bins`. On Linux 7.3.4-202.nobara.fc44.x86_64,
Python 3.14.8 and local loopback, this command passed:

```text
python3 tests/agent_inbox_restart.py
Agent cursor survived restart, offline delivery and replay before saved progress
```

The fixture starts an agent subprocess that reads `wait-inbox`, persists its
last processed ID in an agent-owned file, and exits. While no such subprocess
is running, it sends an unrelated direct message and eligible group and direct
messages. After a service-process kill and restart, a fresh agent process
recovers only the eligible messages in order from the persisted position. A
further agent process exits immediately after retrieving a message but before
saving progress; a fresh process receives that same message again.

This is a purpose-built local agent fixture, not validation of a representative
agent or its real work side effects. The abrupt exit and service-process kill
are not host OS-crash or power-loss tests. Remote operation and the complete
P-10.2 acceptance review remain open.
