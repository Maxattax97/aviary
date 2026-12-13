--------------------------- MODULE Submission ---------------------------
EXTENDS Naturals, Sequences

\* One identity, two distinct serialized requests, one transaction at a time.
CONSTANT Fault
Bodies == {"A", "B"}
VARIABLES phase, body, rows, key, replies, first
vars == <<phase, body, rows, key, replies, first>>

\* Sequence positions stand for record IDs. Zero means no submission key.
\* replies and first are history for the checker, invisible to the server.
Init ==
    /\ phase = "idle" /\ body = "-" /\ rows = <<>> /\ key = 0
    /\ replies = {} /\ first = "-"

Receive(p) ==
    /\ phase = "idle"
    /\ phase' = "pending" /\ body' = p
    /\ UNCHANGED <<rows, key, replies, first>>

Commit ==
    /\ phase = "pending" /\ key = 0
    /\ rows' = Append(rows, body) /\ key' = Len(rows) + 1
    /\ first' = IF first = "-" THEN body ELSE first
    /\ phase' = "ready"
    /\ UNCHANGED <<body, replies>>

Retry ==
    /\ phase = "pending" /\ key # 0 /\ rows[key] = body
    /\ phase' = "ready"
    /\ UNCHANGED <<body, rows, key, replies, first>>

Conflict ==
    /\ phase = "pending" /\ key # 0 /\ rows[key] # body
    /\ rows' = IF Fault = "overwrite" THEN <<body>> ELSE rows
    /\ phase' = "idle" /\ body' = "-"
    /\ UNCHANGED <<key, replies, first>>

Reply ==
    /\ phase = "ready" \/ (Fault = "early" /\ phase = "pending" /\ key = 0)
    /\ replies' = replies \cup {<<body, IF key = 0 THEN 1 ELSE key>>}
    /\ phase' = "idle" /\ body' = "-"
    /\ UNCHANGED <<rows, key, first>>

LoseReply ==
    /\ phase = "ready"
    /\ phase' = "idle" /\ body' = "-"
    /\ UNCHANGED <<rows, key, replies, first>>

Crash ==
    /\ phase # "down"
    /\ phase' = "down" /\ body' = "-"
    /\ key' = IF Fault = "forget" THEN 0 ELSE key
    /\ UNCHANGED <<rows, replies, first>>

Restart ==
    /\ phase = "down" /\ phase' = "idle"
    /\ UNCHANGED <<body, rows, key, replies, first>>

Next ==
    \/ \E p \in Bodies : Receive(p)
    \/ Commit \/ Retry \/ Conflict \/ Reply \/ LoseReply \/ Crash \/ Restart

AtMostOne == Len(rows) <= 1
OriginalPreserved == first = "-" \/ rows = <<first>>
DurableReplies == \A r \in replies : r[2] \in DOMAIN rows /\ rows[r[2]] = r[1]
=============================================================================
