# Periodic decision resurfacing: implementation plan

L-01.2 / SYS-109 needs a way to draw attention to neglected decisions without
answering them, inventing duplicates, or changing the operator's chosen
importance. The service and terminal implement the policy below as a
prototype; representative operator review and broader verification remain open.

The operator can configure a positive interval and a maximum effective
importance for eligibility, or disable resurfacing. The interface must show
the effective policy, including whether it is disabled. Configuration must
survive a service restart and be available to every operator client. Defaults
should be disabled until the operator deliberately selects an interval and
threshold; neither the user story nor the baseline specifies appropriate
values.

For an eligible pending decision with a known service receipt time, the first
due time is receipt plus the interval. A deliberate deferral restarts the
interval at the service-recorded deferral time. Each subsequent period remains
eligible until the operator explicitly acknowledges its resurfacing or defers
or answers the decision. Acknowledgment schedules the next period from that
action, does not answer the decision, and must use a stable action identity so
an uncertain retry cannot postpone it twice. Unknown legacy receipt times and
future timestamps are not silently treated as old; the interface must make
their exclusion discoverable. Priority overrides and project changes affect
eligibility but do not reset the timer.

Present due items in a clearly labeled, bounded resurfacing view reachable from
the primary interface. Exact matches share an entry whose oldest due member is
the target; due, pending and total counts distinguish other originals. An
acknowledgment or answer changes only the displayed member. The view links to the existing decision and its ordinary
answer workflow. It does not insert another request or alter the ordinary
priority queue, and it must not imply that the item has been answered. A due
item remains visible through restart until an explicit action or a policy or
eligibility change removes it. Reviewable policy and explicit acknowledgment
avoid treating a transient screen refresh as operator attention.

Use service wall-clock Unix seconds for stored anchors and an injected time in
storage tests. Calculate due state on read; do not write merely because time
passed. The open interface needs a timer to refresh the resurfacing view at the
next eligibility boundary, alongside change notifications and reconnect reconciliation.
Bound read pages, treat each page as an independent snapshot, and restart
traversal when time or a change can shift it. Clock rollback or a future anchor
must not immediately surface an item; clock jumps and lack of synchronization
must be documented rather than presented as a latency guarantee.

Implementation must include a versioned migration preserving existing stores,
policy and acknowledgment protocol operations, normal CLI and terminal entry
points, and portable interface documentation. Verify threshold boundaries,
repeat periods, deferral, acknowledgment retry and conflicts, answer races,
policy changes, unknown and future times, pagination, restart and live terminal
refresh with a controlled clock where applicable. Record local evidence
separately from remote and representative operator acceptance.
