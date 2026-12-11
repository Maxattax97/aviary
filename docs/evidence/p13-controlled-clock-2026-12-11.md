# Controlled project freshness clock, 2026-12-11

On Linux 7.3.4 Nobara x86_64 with local loopback and a PTY, the accompanying
`tests/project_freshness_clock.py` and test-only realtime shim passed against
revision `52e1448`. The service clock remains real. The terminal clock is set
independently to nine seconds after a retained report, exactly ten seconds
after it, before the report, and then to a new report's timestamp. With a
10-second threshold the live overview showed blocked/fresh, blocked/stale,
blocked/unknown and blocked/fresh respectively; an unreported project showed
unknown. The shim changes realtime only; monotonic timeout scheduling stays
real. It requires Linux, a C compiler and dynamic loading.

`python3 tests/project_freshness.py`, `python3 tests/shared_work_overview.py`
and `python3 tests/independent_work_overview.py` also passed with real clocks.
This local controlled-clock and PTY evidence does not establish representative
operator, remote, physical-terminal or OS-crash acceptance. P-13.3 remains
OPEN because P-13.2 and its other prerequisites remain open and its complete
acceptance still requires review.
