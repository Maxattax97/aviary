# Additional local workflow checkpoint, 2026-12-11

After the P-10 checks in [the companion record](p10-local-workflows-2026-12-11.md),
the following passed against the same built dirty checkout with local loopback
and PTY access:

- `python3 tests/agent_status.py`: independent reports, unknown state, retry
  and restart.
- `python3 tests/handle_message.py` and `python3 tests/followup_terminal.py`:
  message handling and replies, and terminal decision and notice follow-ups.
- `python3 tests/multi_claim.py`: policy snapshots, multiple claims, fencing,
  completion races and upgrade.
- `python3 tests/project_work.py`, `python3 tests/shared_work_overview.py`,
  `python3 tests/independent_work_overview.py`, and
  `python3 tests/overview_linked_position.py`: project and work overviews,
  linked decisions and retained position after insertion.
- `python3 tests/instruction_unicode_terminal.py` and
  `python3 tests/long_recipient_terminal.py`: Unicode editing and cursor
  alignment, plus recipient inspection and exact audience.

The first Unicode run failed its long custom-answer cursor assertion. The
fixture placed 20 `b` characters after `Z`, then moved left 20 times while
expecting the cursor on `Z`; that correctly lands on the first `b`. Changing
the prepared test to move left 21 times made both terminal checks pass. This
test correction remains in the pre-existing uncommitted test changes.

The checkout was based on `9470f02848f693ad0720dce068f5d9db8e05c1ba`
plus the P-10 evidence-only commit. Its tracked diff after the test correction
had SHA-256 `d2892e944c954189db03e51e044fd0d11413545b216746779fd80e8f9cbe9eb9`
from `git diff --binary | sha256sum`. The two untracked test files had SHA-256
`1d0aadbf593f23ad56f29439587b26ceeb48b4eb2b63514b9cb0c1ab7554b76c`
(`long_recipient_terminal.py`) and
`a83eed630bb9eb0ded855db812b5ec0ff5df139ce763b8a6edfb8b6011147012`
(`overview_linked_position.py`). These hashes identify the observed snapshot;
they do not preserve it or provide clean revision-bound evidence.

These local passes are partial checks, not full ticket acceptance. Preserve and
review the existing changes, rerun on a committed candidate, and assess the
complete criteria, dependencies and representative, remote, platform and crash
evidence separately. No ticket is closed by this record.
