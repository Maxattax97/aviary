# Two-machine inbox-wait preparation

On 2026-12-06, `tests/two_machine.py` was extended so the remote peer starts
`wait-inbox` with cursor zero after its uniquely addressed message was accepted,
compares the returned ID and complete payload with the inbox page, and reports
`inbox_waiter_recovered` on success. The peer participant and channel use a
fresh token; the exercise must use a disposable service database.

`python3 -m py_compile tests/two_machine.py` and its `--help` command passed.
A local mocked peer invocation exercised both the matching-result success path
and rejection of a mismatched waiter ID. The mock did not start Aviary or use a
network. The amended script has not been exercised over loopback or between two
machines. The full procedure and its remaining limits are in
[verification](../verification.md#prepared-trusted-two-machine-exercise).
