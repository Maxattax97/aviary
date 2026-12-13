# Evidence register scope reconciliation, 2026-12-13

The ticket report rejected 22 changed backlog rows. Compared each row at the
register baseline `5c23056` with `8e66258`. The inventory and releases are
unchanged, and all 22 entries had `criteria_reviewed: false`; they remain OPEN.
Their current row fingerprints and descriptive fields were refreshed without
certifying any criterion or adding evidence. The baseline rows remain available
at `5c23056:docs/tickets.md`.

Most changes describe local implementation or verification. Five rows also
replaced earlier prerequisite or acceptance text, which must still be considered
when reviewing their full scope against requirements and verification:

- L-01.1: SYS-038 and visible weighting with explicit override precedence.
- L-05.1: SYS-020 and persistent bindings with conflict reporting.
- L-10.1: discovery of matching agents and groups across runtimes.
- L-21.1: ordinary follow-ups and already answered decisions retain their state.
- L-21.2: scope, revocation and report-back contract with the caller.

This reconciliation establishes no ticket completion or new test result. It
restores the report's inventory and scope check while retaining the separate
criterion-level audit and external acceptance gates.
