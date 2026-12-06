# Decision authorship guidance: local evidence (2026-12-05)

On Linux with loopback, this increment passed `cargo test --locked -- --test-threads=1` (76 unit and 39 integration tests),
`python3 tests/skill_smoke.py` and `python3 tests/terminal_pty.py`. The installed skill
example generated an actor-specific question and choices with a recommendation
and reason. The live service retained that request and an explicitly authored
custom answer unchanged, as checked through `operator_record_snapshot`.

The first expanded skill test incorrectly expected the request in the `get`
response and failed with `KeyError`; the rerun used the record snapshot, which
contains that request, and passed. This local example does not replace a
representative review of the guidance; P-16.7 remains OPEN pending that review
and its complete criterion-level evidence audit.
