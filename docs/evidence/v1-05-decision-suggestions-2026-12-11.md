# Decision suggestions and rationale, 2026-12-11

On an isolated archive of `0a42779178befb1a846a9cb36d0786dd9f69f844`,
Linux 7.3.4 x86_64, rustc 1.90.0 and Python 3.14.8 with local loopback and
a PTY, built with `CCACHE_DISABLE=1 cargo build --locked --offline` and ran:

- `python3 tests/decision_suggestions_workflow.py` with test blob
  `9853ca45d79da71c8e79dc0f2a383cbc757e8836`: zero, two and eleven-option
  requests were retained across service restart, displayed and answered through
  the terminal. All eleven options were selected in turn without submission;
  the final recommendation and its rationale were shown and explicitly
  confirmed. Invalid index, absent rationale and empty rationale were rejected.
- `python3 tests/attention_smoke.py`: an unrecommended standalone reason was
  visible in decision details, a recommendation rationale was visible, and
  routine messages and completion notices stayed separate from decisions.
- `CCACHE_DISABLE=1 cargo test --locked --offline --test slice decision_suggestions_and_optional_recommendation -- --test-threads=1`
  passed service-level option, rationale, retry and invalid-input checks.
- `CCACHE_DISABLE=1 cargo test --locked --offline --bin aviary decision_detail_shows_reason_without_recommendation -- --test-threads=1`
  passed the focused standalone-reason renderer check.

These checks cover the local decision behavior; no representative human
session is asserted. V1-05's declared SL-02 prerequisite remains OPEN. SL-02
includes explicit default-listener reachability and trusted two-machine
non-loopback checks that this local test does not establish. Process restart
is not OS-crash evidence. V1-05 remains OPEN while that dependency and the
complete criterion audit are unresolved.

A subsequent criterion review split V1-05 into option usability,
recommendation/rationale, standalone context, and its declared SL-02
prerequisite. The first three have the local evidence above. The prerequisite
is explicitly unevidenced in the ticket register until SL-02 itself meets all
of its cited criteria. The direct V1-05 criteria do not independently call for
a representative operator session or a remote test.
