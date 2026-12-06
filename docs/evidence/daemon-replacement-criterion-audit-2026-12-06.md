# P-16.8 criterion review, 2026-12-06

At 22:07–22:08 UTC, reviewed SYS-143/T-152 and the existing
[daemon replacement investigation](../daemon-replacement-investigation.md)
against source at `8c33584`. This is a source review, not a live replacement
or a new operator acceptance. The source paths below were clean in the working
tree; the broader backlog and verification documents were already dirty.

| T-152 case | Evidence and assessment |
|---|---|
| Matching and mismatch | `src/build_info.rs` accepts an optional builder-supplied revision, while `startup::verify_service` checks service, protocol and database, not the executable. Labels do not prove binary identity, ordering or compatibility. |
| Remote or unidentifiable endpoints | `src/main.rs` passes an explicit endpoint directly to the terminal; automatic startup accepts only IPv4 loopback. The service response is self-reported, so its PID and path are not authority to signal a process. |
| Active clients and unknown outcomes | `src/network.rs` awaits a request in progress on a shutdown signal; there is no demonstrated drain or acknowledgment of all clients. A lost reply remains an unknown outcome requiring the original retry identity. |
| Storage compatibility | `src/storage.rs` rejects newer schema versions; migrations can prevent an older executable from reopening the store. The sidecar lock in `src/network.rs` is not a rollback mechanism. |
| Failed restart and rollback | `startup::ensure_local` reports that a timed-out child may still start and checks the service after readiness. A failed or late start and subsequent accepted writes make blind rollback unsafe. No rollback was demonstrated. |

The existing decision is to avoid automatic replacement with the current
mechanisms; it does not assert that a future safe design is impossible. A live
prototype is not warranted by this source review. P-16.8 remains OPEN: audit the
complete acceptance and decision with the responsible reviewer, establish any
required human acceptance, and bind the evidence to unchanged affected paths.
