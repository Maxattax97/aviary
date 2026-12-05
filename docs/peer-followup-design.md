# Linked peer-agent follow-ups (L-04)

This design describes the initial implementation for SYS-113. A local T-122
service demonstration has passed; broader acceptance remains open. V1 direct
requests already have one correlated response. The
V2 extension should preserve that contract while letting either participant
start another direct request linked to the same exchange, without operator
relay. It does not delegate work, discover capabilities, authenticate a label,
or imply that an agent is online or has acted; those are separate concerns.

## Proposed contract

A new follow-up is a normal, reply-expecting direct message with its own stable
submission identity. It names a retained parent message and is linked to the
root of an existing direct request exchange. The root must be a direct message
that expects a reply. The parent may be the root, a follow-up request, or a
correlated reply to either. Each follow-up inherits the root's channel, context
and activity; its sender must be one of the two original participant labels,
and the recipient is the other. Participants are routing labels, not proof of
identity. Each follow-up has its own single correlated response through the
existing reply operation. Multiple follow-ups and branches are allowed, including
before a previous response arrives; creation does not revise or answer an
existing request. A plain group message or a direct message that does not expect
a reply cannot start an exchange.

Persist the follow-up message, recipient snapshot, root and parent links, and
retry identity in one transaction. An acknowledgment follows commit. Identical
retries return the same message and links, even after replies or restart;
conflicting reuse fails. A missing or malformed root, unrelated parent, invalid
participant or invalid content must fail without reserving an identity or
creating a partial message. Retain links independently of optional activity
strings. A new message can only link to an existing parent, making cycles
impossible. Existing message and reply reads and old clients keep their current
meaning; older clients cannot discover the new link automatically.

Provide bounded, ID-ordered exchange reads rooted at any exchange request or
response. Each returned entry identifies its message, whether it is the root,
a follow-up or a response, and its immediate parent; response entries point to
their request. Return an explicit continuation cursor and document that pages
are independent snapshots, not an atomic traversal. New follow-ups use the
existing recipient inbox and change hints; after reconnect clients reconcile
retained state. A reader may obtain an individual request's response with the
existing response operation. Reads and subscriptions do not imply handling or
receipt. Database migration and the service, CLI reference and portable skill
must be updated together; existing records and retry identities must survive.

## Verification needed

T-122 must exercise two distinct agent labels: create a direct request and
response, send a linked follow-up in the other direction, answer it, and
retrieve the complete relationship from both sides without operator relay.
Also verify branching, inherited context and channel, unrelated or non-direct
parents, a third label, empty or conflicting submissions, lost replies and
identical retries, concurrent submissions, pagination and reconnect/restart.
Test migration from the preceding schema with existing messages, responses and
retry keys intact; inject a failed write to check transaction rollback. Include
normal CLI and portable-skill examples. Explicitly separate local process
restart from remote, OS-crash and representative agent acceptance. A protocol
demonstration alone does not establish those wider gates.
