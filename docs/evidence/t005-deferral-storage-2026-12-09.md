# T-005 deferral storage evidence

On 2026-12-09, added a storage-operation test for the amended SYS-005
criterion. In a disposable SQLite database it creates two same-importance
requests, defers the first, adds a third, and deliberately defers the first
again. It checks the queue after each action, distinct deferral event IDs,
unchanged order and receipts on retries of both identities, and an unanswered
request. After closing and reopening the database, it verifies queue order,
retry receipts and the two requester events again.

The test passed in the existing dirty checkout. It also passed against a clean
archive of commit `9003941c6b16ff68705fa9718a3a66cf8ea9444a` with only the new
queue test copied in; all 95 binary unit tests in that snapshot passed:

```text
CCACHE_DISABLE=1 CARGO_TARGET_DIR=/tmp/aviary-deferral-head-target cargo test --locked --offline --manifest-path /tmp/aviary-deferral-head-20261209/Cargo.toml --bin aviary -- --test-threads=1
```

In the dirty checkout, `cargo test --locked -- --test-threads=1` passed all
102 binary unit tests, then two socket-dependent integration cases failed and
the integration executable aborted in the bundled libzmq signaler. Socket
creation was separately denied with EPERM in this environment. The new test
uses the storage operation interface and database reopen; it does not exercise
the service listener, terminal, actual requester disconnect, process kill,
OS crash, remote network, or representative operator. V1-04 and P-02 remain
OPEN until their full applicable criteria and evidence are assessed.

A commit attempt in the original checkout was rejected by the auto-fixing
Clippy hook because unrelated staged and untracked work was present. A second
attempt in a clean detached worktree passed the 95 binary unit tests but its
full test hook hit socket-dependent failures and a libzmq SIGABRT; its Clippy
hook also failed to bind a TCP listener with EPERM. No commit was created.
Rerun the complete hooks in a loopback-capable environment; preserve the
original staged `.gitignore` and all unrelated work when committing.
