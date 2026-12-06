# Local daemon replacement investigation (T-152)

## Decision

Do not automatically replace a running daemon with the current information and
protocol. For automatic local startup, continue using a service that passes the
existing service, protocol and database checks; if those checks fail, report the
failure and leave it running. These checks do not establish binary compatibility. The
operator can arrange a maintenance window and use their established service
management and backup procedures. A build-label mismatch is diagnostic, not
proof that one executable is newer or safe to install.

## Evaluation against the current implementation

- **Matching and mismatched builds:** `service_info` reports self-declared build
  labels, and the revision is optional and supplied by the builder. A matching
  label does not establish identical binaries; a mismatch gives no ordering or
  compatibility guarantee. Neither is authority to signal a process.
- **Remote or unidentified endpoints:** the service protocol is unauthenticated.
  Even a loopback response containing a PID and database path does not prove
  process ownership, executable identity or that the PID has not been reused.
  Remote, malformed, unavailable and old endpoints must not be signaled.
- **Active clients and uncertain requests:** shutdown waits for the request
  currently being handled, but a reply can be lost and clients may still have
  queued work or subscriptions. The service has no drain handshake covering
  every client. Existing stable retry identities and explicit unknown outcomes
  remain necessary across any operator-managed interruption.
- **Storage compatibility:** opening storage runs migrations and rejects a
  database with a newer schema than supported. A successful upgrade can make
  the old executable unable to open the database. The sidecar lock prevents
  concurrent service ownership; it does not provide downgrade or rollback.
- **Failed restart and rollback:** startup binds before opening storage, checks
  readiness and verifies the expected database. A timeout can still mean that
  the service starts later. A competing listener, migration failure or a
  partially completed maintenance operation makes blindly launching the old
  binary unsafe; restoring an old database snapshot could also discard writes
  accepted after that snapshot.

A future design would need a reliable local ownership and executable identity
mechanism, a compatibility policy, coordinated quiescence with unknown-outcome
reconciliation, and a tested recovery plan that preserves acknowledged writes.
Those are prerequisites to evaluating a prototype, not claims that such a
prototype is impossible. This source inspection is an engineering decision; it
does not demonstrate a restart, rollback, remote behavior or operator approval.

## Reproduction and source boundary

At revision `bc4e3963b8306ac5041a50e6982b3f90ea3caa31`, inspect
`src/startup.rs` (`verify_service` and `ensure_local`), `src/main.rs` (explicit
and default terminal entry points), `src/network.rs` (service identity, listener,
lock and signal handling), `src/storage.rs` (schema guard and migrations),
`src/build_info.rs`, and the overview build query in `src/client.rs`. Compare
their behavior against every T-152 case above. The explicit-address terminal
connects without starting or replacing a service. The startup identity check
accepts service name, protocol and canonical database path; it does not compare
builds or authenticate the responder. This is source analysis and does not prove
that an operator can safely perform a manual replacement.
