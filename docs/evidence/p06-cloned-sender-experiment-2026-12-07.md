# P-06 sender-clone experiment

At 09:50–09:51 UTC on 2026-12-07, modified the temporary writer-fence
prototype, not the checkout's transport. The experiment clones a peer's
`futures::channel::mpsc::Sender` while holding the peer-map guard, drops the
guard, then awaits the send. The intended purpose was to avoid holding a map
guard across a potentially blocked queue send and allow replacement to take
place. The [review patch](p06-cloned-sender-experiment.patch) is relative to
the earlier temporary writer prototype, not to production; it includes the
failed tests described below and is not an acceptable fix.

Two tests attempting to establish a pending send with a full capacity-one
channel failed at the initial `Poll::Pending` assertion: the cloned sender
successfully sent instead. A separate actual generic-backend in-memory test
then registered two peers, left a capacity-one receiver unread, and performed
100 sequential `send_to_peer` calls. All 100 returned successfully; draining
the receiver yielded 100 messages. The candidate backend SHA-256 was
`59b5087d5ff87f36e345b8175e1a6483a6e9a5b227c2086c456d9d508adef7ad`.
The passing test asserts this **defect in the experiment**, not a requirement:

```text
timeout 15s env CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-writer-fence/zeromq/Cargo.toml --no-default-features --features tokio-runtime,tcp-transport --lib cloned_sender_can_bypass_original_capacity -- --nocapture
```

This controlled test shows that creating a fresh sender clone per send is not
a safe way to preserve the intended peer queue bound. It does not establish
live socket behavior or a memory bound in the existing implementation. A design
must share a bounded send resource across in-flight operations, avoid holding a
peer-map guard across an await, and fence send outcomes and cleanup by session;
check backpressure, cancellation, fairness and both current and replaced peers.
Other session-fencing and acceptance gaps remain as recorded in the preceding
experiments. P-06 stays OPEN.
