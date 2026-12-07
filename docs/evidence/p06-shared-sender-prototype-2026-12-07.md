# P-06 shared bounded-sender experiment

At 09:52–09:53 UTC on 2026-12-07, evaluated the standalone
`tests/prototypes/p06_shared_sender.rs`, SHA-256
`ce122f21ad5a7dcef63651eec68eaf3fc60cfc1bad725db847d359be63c58df1`.
It wraps one futures mpsc sender in a reference-counted asynchronous mutex;
cloning the wrapper does not clone the channel sender. It is not connected to
Aviary or the vendored backend.

`CARGO_TARGET_DIR=/tmp/aviary-fair-queue-repro/target python3
scripts/shared_sender_prototype_check.py` creates an offline temporary crate and
passed four controlled in-memory tests: repeated shared-handle clones cannot
enqueue 100 messages into an unread capacity-one channel; dropping a pending
send releases the mutex; cancelling one waiter allows another to complete after
capacity is freed; and replacing a handle does not silently redirect an old
pending send to the new channel. These tests poll futures manually; they do not
verify all schedules, multithreaded races, live networking or Aviary behavior.

The last test also shows an unresolved semantic issue: a pending operation can
still complete on the old channel after a replacement. Session identity,
retirement, in-flight operation outcomes and retry behavior must be defined and
fenced. The nonblocking method currently distinguishes mutex `busy` from queue
`full`; mapping busy to full in the ROUTER notification path could incorrectly
assume the queue already contains a hint, so coalescing must be redesigned or
proved safe. A mutex also permits a growing number of waiting futures unless
callers bound concurrency, and fairness and performance are unmeasured. This is
an engineering experiment, not a production change or P-06 acceptance. It must
be integrated and tested across actual backend, cache, subscriber and transport
paths before any live acceptance claim.
