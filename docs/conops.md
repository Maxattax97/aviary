# Concept of operations

**Status:** Draft for review. The [story baseline](user-stories.md) is authoritative for stakeholder intent. Agents manage execution; the system manages attention; the human manages decisions.

In the intended local workflow, an operator opens Aviary without separately starting a service; Aviary starts the local service if needed or reuses the intended running instance. The service continues after the terminal closes. This local startup and reuse workflow has been exercised; platform and operator acceptance remain open. The keyboard-operated interface offers shortcut help on demand and may show concise contextual hints, rather than a persistent full shortcut list. Its presentation uses terminal-controlled basic colors and non-color cues, with local basic-color and monochrome checks; broader accessibility and terminal acceptance remain open. V1 serves one user on a central service that listens on localhost by default, with no application authentication. The operator may explicitly select a network interface for a trusted local cluster. A future shared deployment must isolate each user’s channels and communications. Agents, using a documented CLI and portable skill, submit requests with an explanation, work context, optional supporting context, suggested answers and optionally a recommendation with its reason. The interface consolidates actionable requests and orders them by importance. The operator controls importance; agents may suggest or infer defaults from work context. The operator inspects context when needed, confirms a suggested or custom answer, or defers the request and returns to it later. A recommended answer is presented first and preselected, but no answer is sent until the operator confirms it. Project updates identify progress, blockers and results. For the normal outbound instruction, the operator enters only the text; Aviary supplies a new retry identity and targets the `all` channel as a group, with explicit confirmation before sending. `all` members receive the group message. In the V1 target workflow the operator can opt in to a visible named recipient, then confirm the send. Group messaging and shared-work submission are separate actions. The current terminal supports the default group send and distinct shared-work submission. Named-recipient terminal composition is planned.

In the operator workflow, a compact overview distinguishes decisions, messages and completions and indicates incomplete or unavailable data. The operator can find retained communications by text, agent or work context, browse previews, open details and return without unnecessarily losing place or an unsent draft. View and selection remain identifiable; action outcomes distinguish accepted, explicitly rejected and unknown results. Long content is readable as visible lines and survives resizing. These behaviors are implemented and locally exercised in selected scenarios; broader terminal and representative operator validation remain open.

Agents exchange messages through channels that can support one or many senders and recipients, and can address an individual or group. A V1 agent may send a targeted request to another agent and receive one correlated response, including when a requester waits or returns after restarting. Richer autonomous coordination remains subject to the later stories. Related activity references link exchanges without imposing a project hierarchy. The attention interface is a client of messaging infrastructure, not the agent execution or orchestration system.

Agents on separate machines connect to the explicitly selected network interface. Participant names are routing labels, not authenticated identities; every process that can reach the listener is trusted in V1. An accepted communication persists across service crash and restart. Identical retries with the same identity return the existing request; reuse of that identity with different content is rejected. A disconnected agent can retrieve communications accepted for it during the interruption after reconnecting; this does not promise submission to an unreachable service. The interface can close while communication continues. Operators can inspect request history and outcomes; neither automatic rollback nor cancellation of already acted-on instructions is implied.

**Validation scenarios:** Observe an operator process a mixed queue, make a one-confirmation recommended choice, investigate context, defer and recover a request, and resume interrupted work. Evaluate whether routine execution stays out of the way and whether the workflow actually reduces attention cost. Validate multi-machine recovery and access with representative participants. These user observations complement, but do not replace, requirement verification.

## Queue and interface workflow (updated 2026-11-12)

The operator browses a vertical list of decisions and reads the selected item's vertically arranged details in visually distinct areas. Focus distinguishes list navigation from answer selection; the interface retrieves additional data in the background and shows loading or failure without implying that a partial view is complete. Short success notifications disappear, while rejections and uncertain outcomes remain actionable. The composer shows the `all` destination and sends on an explicit action without a separate review screen. Existing keyboard and color choices are subject to usability review.

When the operator focuses a text editor, the terminal shows one block cursor at the insertion point without an extra caret. Moving and editing text retain the existing focus and cursor-restoration behavior, including across supported wrapped lines.

An agent lists pending decisions, possibly using API pages, and may propose a positional swap within one effective importance level. The service must prevent a stale or concurrent swap from affecting unintended items; a caller refreshes and decides what to do after a conflict. The operator's control of importance remains. Deferral keeps the decision pending, moves it to the end of its importance group and records a durable requester event; local tests cover that behavior, while broader acceptance remains open.

The operator can submit to the shared-work queue while no agent is listening. Agents discover and claim the item under the deployment's single- or multiple-claimant policy. After interruption they inspect active claims and recover an unknown outcome by retrying the same action identity. When a claim is stranded, an operator or participating agent can explicitly return it to circulation under the policy. Resolved work leaves the active list and remains in history. The current local implementation supports single claims. Multi-agent completion and recovery are planned.

## Named delivery and agent recovery

An agent starts a blocking message wait for its participant label. While it waits, a group message becomes available to all addressed members. A later opt-in direct message wakes the intended recipient. The operator sees the destination before confirming. If acknowledgment is lost, the operator checks the outcome or explicitly retries with the same identity and content. If the recipient disconnects or starts a fresh session, it resumes from its saved position and recovers accepted work. A recipient can record handled state so it can restart without repeating completed triage. The workflow uses the Aviary CLI and portable skill from any harness or orchestrator.

## In-flight and stale work

The operator opens the overview and identifies work that is progressing, blocked, stale or missing a status report. A work item can have multiple reported owners and a pending decision. The operator opens that decision or follows up with the owning agent. A new meaningful report updates the displayed age. The overview does not infer progress from the mere presence of a connection. The existing project view is a starting point for this workflow. Validate whether the new view helps an operator identify what needs follow-up without opening each agent session.

## Operator feedback workflow

The operator scans aligned detail properties and a visually distinguished recommendation, if one was actually supplied, then explicitly confirms an answer. Receipt time and age are readable; list navigation wraps across boundaries. Agent-authored decision wording identifies the actor responsible for each action. The operator can inspect running client and service versions; on a mismatch the safe local replacement path is still under investigation, including an explicit fallback when replacement is unavailable.

## Project context and follow-up

The operator scans the Projects pane while working in Decisions. It shows active
project priority, state and update freshness. A stale project is discoverable
even if it is outside the first page. The operator moves focus to the project,
reads its latest meaningful update, and returns to the same decision and draft.
A blocked project can also have a fresh update. Missing reports are shown
explicitly. If a project read fails, the pane identifies the failure while
Decisions remains usable. Recovery restores valid focus and selection.

The responsible agent reports progress, blockers, handoffs and final results on
the project. When the operator needs to act, the agent opens a linked decision.
The operator can open the decision from the project and see the project in the
decision details. A project update or completion leaves the decision available
for explicit resolution. After completion, the operator can find the project
and its result from Decisions. Shared and standalone work retain outcomes on
their own work records.

The operator can reply from a decision or a work report to its author, with the
source retained in history. If the send outcome is uncertain, the same
submission identity recovers it. Previously accepted notices remain available
through retained history and search. Routine reporting uses the work views.

The operator starts from Decisions and the Projects pane. Agents report status
on work records and submit a linked decision when the operator needs to act.
The operator can find an earlier addressed message through search and history
and reply from the retained exchange when applicable. The operator can still
compose outgoing instructions. Agents continue to use their message inboxes
and resume deliveries through the documented interfaces.
