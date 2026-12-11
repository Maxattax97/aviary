# Linked decisions and work overview position, 2026-12-11

On Linux 7.3.4 x86_64, rustc 1.90.0 and Python 3.14.8 with local loopback
and PTYs, exercised an isolated archive of
`1a94fb9b8ea5bb48d679dba5c03efd8f0e01ecf1` plus the overview candidate.
The tested `src/client.rs` and `src/storage.rs` Git blobs were
`b5f76be3282cc6f4cc3044808be1769f55cf49d0` and
`566183c642dc3ca96e632ec8e80d7ac846f2a2d1`. The tested linked-position
workflow blob was `8d0063175e1eebfbf7ebd2a20af9e9ebab2130f4`.

`CCACHE_DISABLE=1 cargo test --locked --offline -- --test-threads=1` passed
118 binary and 45 integration tests; seven terminal integration tests were
ignored by default. A subsequent focused `work_selection_scan_stops_at_page_limit`
rerun passed after adding an assertion that both passes share the 1,000-page
budget. `cargo fmt -p aviary -- --check` passed.

`tests/project_work.py`, `tests/shared_work_overview.py`,
`tests/independent_work_overview.py`, and `tests/overview_linked_position.py`
passed. Together they exercise opening a linked pending decision, returning to
the work view, retaining selection and reading position, insertion ahead of an
independent item, removal before a shared item across page boundaries, and an
explicit retryable uncertainty when a selected item is no longer found. The
state tests additionally exercise an unobserved change that moves the target
back into an already scanned page, cancellation, stale responses and the
shared page limit. A second pass finds the target in the tested interleaving;
if both passes miss, the interface retains the old selection and reports an
unconfirmed result instead of silently selecting a stale fallback.

The seven P-10 local workflows in
[the earlier record](p10-clean-local-2026-12-11.md) also passed on this
candidate. These results do not establish a snapshot across offset pages,
correctness under arbitrary repeated mutation, every overview request type,
remote use, a physical terminal or representative operator acceptance.
P-13.2, P-16.5 and L-05.3 remain OPEN pending their full criteria and
applicable acceptance; local process tests are not OS-crash evidence.
