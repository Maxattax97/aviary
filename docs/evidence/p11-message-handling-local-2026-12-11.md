# Message handling and follow-up workflows, 2026-12-11

On Linux 7.3.4 x86_64 and Python 3.14.8, with local loopback and PTY access,
ran the following against the isolated source and dependencies of
`646e5f50e9bf5765e852d50244b7f97198535a29`, plus the updated
`tests/followup_terminal.py` with Git blob ID
`7e71d8f4662e9dfed51e201462558068e17e14a4`:

- `python3 tests/message_state.py` passed per-recipient read and handled
  transitions, repeated transitions, pending discovery, restart, concurrent
  transitions and a schema-5 upgrade.
- `python3 tests/handle_message.py` passed handling with and without replies,
  linked history, an unreceived reply followed by an identical retry, a
  concurrent handling race, rollback and restart, and a schema-6 upgrade.
- `python3 tests/followup_terminal.py` passed directed decision and notice
  follow-ups, displayed destination and source, retry/conflict behavior,
  unavailable-route rejection and retained links after restart. The updated
  assertions additionally retrieve both original directed messages after
  restart and confirm their exact retained content and participant targets.

These are scoped local process and PTY checks. They do not establish remote
operation, representative operator or agent acceptance, all failure cases, or
OS-crash recovery. P-11.1 through P-11.3 remain OPEN pending full criterion
and dependency review and applicable broader acceptance.
