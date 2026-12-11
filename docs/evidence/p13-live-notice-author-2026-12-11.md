# Live notice-author discovery, 2026-12-11

On Linux 7.3.4 Nobara x86_64, Python 3.14.8 and local loopback with a PTY,
`python3 tests/agent_status.py` passed on revision
`14fb041c97e0e23663a88ffec2db94dd3ea786fa` plus the accompanying test
change. While the agent-status overview was open, a new completion notice from
an otherwise unknown agent caused that agent to appear as unknown without
manual refresh. The workflow also checked previously known labels, distinct
reports and times, updates, retry, dismissal and service-process restart.
This is local automated evidence, not representative operator or remote use.
