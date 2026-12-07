# P-06 round-robin send cancellation reproduction

At 09:36 UTC on 2026-12-07, ran
`CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target python3
scripts/round_robin_cancel_diagnostic.py` on an archive of
`84c545b1aa9d9d183085208b31dfee96c1eb5b0d`. The backend source SHA-256 was
`d2e601c8242d3b58c7af2ce7bad53d7a1caca23d072d69cfce2e0d73c980bef8`.
The script injects a helper into a temporary copy and tests the actual generic
backend's `send_round_robin` with two registered PUSH peers and in-memory peer
channels. It fills the first channel, polls a send until it is pending, drops
that future, and then sends three messages while draining the second channel.
The output was `peers=2, scheduled=1; three sends went to second peer`.
Assertions check that the pending send was cancelled, both peer records remain,
the round-robin queue lost one entry and the second channel received all three
later messages. Exit zero means the current defect was reproduced, not that the
requirement passed.

The queue entry is popped before awaiting capacity and restored only after a
successful send; dropping the future in that interval omits restoration. This
is a controlled in-memory demonstration, not a live socket or proof that Aviary
uses this exact PUSH cancellation path. It does not establish the outcome of
the cancelled message, frame delivery or behavior under all races. A fix should
restore scheduling on cancellation while preventing stale session requeue after
replacement or disconnection, and must distinguish all peers busy from no
peers. Test the actual backend under those interleavings, verify FIFO fairness
and boundedness, and complete the session-fencing and live acceptance work.
P-06 remains OPEN; no production change is claimed.
