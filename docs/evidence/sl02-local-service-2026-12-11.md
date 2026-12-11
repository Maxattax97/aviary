# Structured service and CLI, local checks, 2026-12-11

On Linux 7.3.4 x86_64, rustc 1.90.0 and Python 3.14.8 with local loopback
and a PTY, tested an isolated archive of `0a42779178befb1a846a9cb36d0786dd9f69f844`.
The product source, build inputs and tests listed below are unchanged through
`8e3baa73cf024ac5081a7b9a35853584a68f522f`.

- `python3 tests/cli_reference.py` passed the executable documented CLI
  decision, message, reply, notice and history workflow, parsing its JSON.
- `python3 tests/decision_slice.py` passed a restarted requester wait,
  terminal confirmation, service restart and identical submission retry.
- `python3 tests/terminal_pty.py` passed suggested, alternative and custom
  answer workflows with exact structured responses and no early submission.
- `CCACHE_DISABLE=1 cargo test --locked --offline --test slice durable_retry_and_single_answer -- --test-threads=1`
  passed durable retry, restart, competing answer submission and correlated
  retrieval checks.
- `python3 tests/default_listener.py` observed the default local service
  listening on `127.0.0.1:7432` and accepting a local request. The separate
  [two-machine rehearsal record](two-machine-rehearsal-2026-12-11.md) describes
  the fixed local orchestration and its limitations.

These checks do not show that a remote host cannot connect to the default
listener, or demonstrate an explicitly selected non-loopback listener from a
second machine. SL-02's SL-01 prerequisite and these explicit remote checks
remain open. No representative-operator or OS-crash acceptance is claimed.
