# Pending decision revision proposal (L-02)

Status: service operation, terminal editor and recipient inspection command implemented provisionally; live
acceptance remains open. SYS-111 allows an operator
to propose a revision linked to a pending decision. Existing clarification is a
reply-expecting linked message; it does not change the submitted request.

## Safety boundary

Existing answer operations identify a decision and an option index, not the
request revision displayed to the operator. Replacing the stored request in
place would allow an old client to answer a different option from the one it
saw. It would also change the payload associated with the original submission
identity. Do not mutate that payload or reinterpret an existing answer.

## Proposed workflow

The operator starts from a pending decision and edits a complete proposed
question, explanation, context, action detail, options, recommendation and
reason. Show the source decision, its requester, the proposed fields and the
fact that sending is a proposal, before explicit confirmation. The original
identity, agent, activity and importance are source context, not editable
claims about a replacement. Preserve the exact original record and expose the
proposal alongside it in history. A proposal does not answer, supersede or
modify the decision; the requester must decide what to do next. A subsequent
replacement is a separate submission and must not be presented as an automatic
revision or as resolution of the original. Participant labels are routing
labels, not authentication.

Use a stable new submission identity and persist the proposal and source link
atomically. An identical retry returns the original result even after the
source is answered; changed content under that identity is rejected. Serialize
the pending check and creation with answer writes: if the answer commits first,
a new proposal is rejected; if the proposal commits first, a later answer is
still possible. An uncertain receipt keeps the same source, destination,
identity and proposal for retry. Failed validation or storage must leave no
partial record or reserved identity. Reconnect and restart must retain the
proposal and its source association.

The service operation stores a version-marked JSON object in a linked,
reply-expecting message, using the existing inbox and history links. Older clients
must continue to see the original request and its existing answer semantics.
They may not understand proposals. The recipient can use `inspect-proposal`
to validate the retained message target and fields and recover its source link,
original request and recorded answer. The reads are separate snapshots; a later
answer remains possible. It requires a compatible service and does not
authenticate routing labels. The design does not authorize direct edits
or claim that the recipient read, accepted or acted on a proposal.

## Verification before integration

Exercise full-field editing and review, exact round-trip and source navigation,
independent answer and proposal races, identical and conflicting retries,
failed-write rollback, restart, pagination, and old-client behavior. Verify
that original option indices and submission retries retain their old meaning.
Run the terminal workflow and portable agent retrieval with a live service;
separately record remote, representative operator and OS-crash limits. Define
how a recipient discovers and reads proposals before declaring the workflow
complete.
