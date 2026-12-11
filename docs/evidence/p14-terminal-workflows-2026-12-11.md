# Primary terminal workflows, 2026-12-11

On Linux 7.3.4 x86_64 and Python 3.14.8 with local loopback and PTY access,
ran these checks against an isolated archive of
`fd56fd1f1b1386d842a3ec812b42ba7416708ced`. Subsequent commits through
`9e93c7780375681be7ad1595836641d4b049d8f7` changed only P-15 tests and
evidence, leaving the product and these original test inputs unchanged.

- `python3 tests/receipt_age_terminal.py`: fixed stored receipt times display
  in UTC; decision and notice ages advance with real elapsed time while the
  stored records and decision order remain unchanged. This is not an injected
  controlled-clock test.
- `python3 tests/decision_count_terminal.py`: counts change in inbox and
  notices, become unavailable after disconnect or a read failure, and recover.
- `python3 tests/primary_navigation.py`: direct switching among the three
  primary views, composition from each, and shortcut characters retained in
  an instruction or custom-answer draft.
- `python3 tests/notice_priority_terminal.py`: explicit priorities, unspecified
  priority and independent dismissal.
- `python3 tests/action_detail_terminal.py`: action detail inspection,
  correlated approval and non-execution. A rerun with test Git blob
  `2939b7f8b87c3ffb11984b33527f4a58656d56af` also checked the omitted-detail
  decision does not show the previous action and accepts a separate answer.

All five passed. These are local checks; a PTY and real elapsed time do not
establish representative operator acceptance, other terminals, remote use,
an injected clock or OS-crash behavior. The P-06 dependency for P-14.2 remains
open. P-14.1 through P-14.5 remain OPEN pending complete criteria and
prerequisite audit and applicable broader acceptance.
