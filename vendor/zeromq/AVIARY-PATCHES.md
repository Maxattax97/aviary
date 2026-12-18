# Aviary local modifications to zeromq 0.7.0

This directory contains the MIT-licensed upstream Rust ZeroMQ implementation.
Aviary uses a local copy because upstream 0.7.0 does not expose receive-frame,
aggregate-message, multipart-frame-count, or peer-send-queue limits.

- `SocketOptions::message_limits` sets receive bounds before allocating a
  frame. An oversized frame closes its peer connection. An overlong multipart
  message is discarded one frame at a time, after which the connection can
  receive the next message.
- The peer send queue is limited to 64 messages. The ROUTER exposes a nonblocking
  `try_send` and peer-liveness query. Aviary drops a reply if its queue is full
  and treats a lost reply as an unknown outcome; change hints can coalesce.
- Unit tests cover oversized frame headers, multipart recovery, and a full peer queue retaining hints while another peer progresses.

- The greeting exchange requires the peer to use the same `NULL` mechanism and
  a zero NULL server-role byte. It rejects nonzero mechanism padding and invalid
  role bytes. Recognizing a `PLAIN` or `CURVE` name does not implement those
  mechanisms; mismatched peers are rejected before the READY exchange.

These are Aviary-specific changes, not claims about upstream support. Review
them against upstream changes when updating this copy. The license is in
`LICENSE.md`.
