# Binary ticket completion and evidence

The countable backlog has two states: **VERIFIED COMPLETE** and **OPEN**.
Unstarted, implemented but unverified, failed, skipped, stale, missing evidence,
and externally blocked work is OPEN. Completion requires every applicable
approved acceptance criterion and any required human acceptance to have passing,
reproducible evidence at the relevant revision and environment. Do not weaken
scope or acceptance to close a ticket. Reopen a ticket when an affected change
invalidates evidence. Progress notes and blockers are separate from the count.

`docs/ticket-evidence.json` is the structured evidence register; run
`python3 scripts/ticket_report.py` to validate inventory and print counts. Review
the full approved scope, cited requirements and tests before setting
`criteria_reviewed` to true. Split independently passable obligations into
criteria, and record each description, requirement and test IDs, and evidence
with PASS, exact revision, command or human procedure, environment, affected
paths, and a link
or path to its recorded result. Human acceptance must identify the actual
procedure and record. A local PTY is not a physical terminal or representative
operator; separate two-machine checks and actual OS-crash evidence from loopback
and process-kill tests. The register does not replace the detailed evidence in
verification.md. Its review flag is a human/engineering attestation that the
criterion list is complete, not an inference by the reporting script.
The review flag must be the JSON boolean `true`; criteria, requirement IDs,
test IDs and evidence must be nonempty lists with nonempty text fields.

The script requires a full immutable Git commit ID that is an ancestor of HEAD and its
declared affected paths to be unchanged in both the index and worktree. Choose
those paths to include every implementation, test, dependency, configuration
and acceptance document that can invalidate the criterion. A change outside
the declared paths can still invalidate evidence, so reviewers must reassess
scope when changes occur. Do not interpret OPEN as proof that behavior is absent.
Affected paths are literal repository paths, not Git pathspec patterns.
Local evidence records must be tracked regular files with no uncommitted
changes; optional `#fragment` suffixes identify sections but are not checked
by the script. The script does not fetch external evidence links, so reviewers
must verify their availability and contents separately.
The scope hash covers the entire backlog row, including its status: changing a
status also requires reviewing and refreshing that ticket's register entry.
It cannot certify that an attested criterion list or evidence record is truthful:
reviewers must inspect both. Inventory mismatches fail rather than silently
changing a denominator. Update the register and its denominator-change note when
tickets are added, removed, split or reclassified. The baseline is an inventory
and evidence-audit starting point, not a retroactive certification of every
historical result. Until individually audited, all tickets remain OPEN.

SL and ZM prerequisites, V1 rows and P workflow items belong to V1, their
first dependent release. Later individual L tickets belong to their assigned
V2 or V3 release. P-09 through P-15 and L-01, L-05, L-09, L-10, L-20, L-21
are umbrella rows and excluded; their actionable children are counted. L-19 is
an individual ticket, not an umbrella. V1-32 is excluded pending approval of
its proposed baseline. On approval, include it and record the denominator
change. The script rejects missing, duplicate,
extra or misassigned records. Scope and release assignments remain governed by
the approved backlog, not by this counting convention.
