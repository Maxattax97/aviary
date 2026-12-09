# P-06 request-session capacity at 1,024

At 09:41–09:43 UTC on 2026-12-09, extended the isolated
[registry-cap experiment](p06-peer-registry-cap-2026-12-09.md). The
[relative patch](p06-peer-cap-full-scale-experiment.patch) uses the same
1,024-entry threshold in the synthetic test and non-test candidate. The test
created 1,024 in-memory framed peer sessions and issued a service-info request
from each. A 1,025th session attempted a channel-creation mutation; it was
retired without a response, and an independent SQLite query after service
shutdown found no channel with that name. An existing peer received a response
at capacity. Same-identity replacement, stale-session retirement protection,
and admission after freeing a slot also passed.

The candidate now performs stale-registry pruning at capacity only for a new
identity, avoiding a full current-session scan for every request from an
already tracked identity. All 105 candidate binary unit tests passed after that
change. The targeted capacity test passed again after adding the existing-peer
response check. The final tested candidate network SHA-256 is
`4a17ca3f151246e8ff6e974414aaaffb20e580b835e82b79d91f37e45070b4e8`.

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-20261207-snapshot-target cargo test --locked --offline --manifest-path /tmp/aviary-retire-service/Cargo.toml --bin aviary tracked_peer_capacity_probe -- --test-threads=1
```

This is a sequential synthetic workload, not a real listener, connection flood,
latency measurement, memory bound, or client reconnect test. The admission
policy, lost-response behavior and all earlier P-06 candidate limitations remain
open. No production code was integrated; P-06 and T-070/T-071 remain OPEN.
