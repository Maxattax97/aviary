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

## Session-retirement experiment

At 09:54 UTC, extended the standalone prototype with a shared one-shot
retirement signal and a biased select between retirement and the shared send.
Seven total controlled tests passed with the same offline runner. The three new
checks cover a blocked old send observing retirement before capacity frees,
a send begun after retirement, and two manually repolled waiters observing the
same retirement. In these tests no new payload was found in the old queue.
The current prototype SHA-256 is
`11c78dabf3dad4bc94af1524105b67c298fb19b3ea921a43f7b5f688f20352f0`.

The tests do not prove task wake delivery, all simultaneous enqueue/retirement
interleavings, or absence of delivery after retirement. The prototype reports
`Unknown` if retirement is observed immediately after a send completes, but
retirement can still race after that check. Queue insertion is not durable
acceptance; callers must retain stable identities for uncertain outcomes.
The prototype also has not been connected to peer registration or writer
cleanup, and a production design must define its linearization point and
bound waiting operations.

Source review of `src/network.rs` confirms that the subscriber hint path treats
`ZmqError::BufferFull` as evidence of an already queued hint, while any other
error removes the subscriber. A shared-sender mutex returning `busy` does not
by itself establish either condition. It must not be mapped to either branch
without an independently verified retry/coalescing policy. The service uses
`try_send` in its event loop, but this review does not prove that a future
transport integration has no concurrent sender access. Live service, remote
and broader P-06 acceptance remain OPEN.
