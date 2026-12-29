# Agent attention and messaging system — user stories

**Status:** Working story baseline, updated 2026-12-02 after operator review. Release targets guide requirements work. See [verification](verification.md) for implementation evidence and acceptance status.

**Purpose:** Input for systems requirements engineering, verification planning, architecture, and implementation backlog.

## Product intent

> Agents manage execution. The system manages attention. The human manages decisions.

The human must not have to monitor an orchestrator agent's scrolling output or individual agent conversations. The system presents concise, prioritized decisions and current project status; it also accepts outgoing instructions. An orchestrator agent coordinates other agents. Aviary also supports independent agents and, in V1, agents running on separate machines.

## Status legend

- **V1:** Target for initial release, subject to an executable vertical-slice and sizing review.
- **V2:** Desired near-term follow-up.
- **V3:** Later release target.

**Counts:** 100 active stories (73 V1, 18 V2, 9 V3).

## User stories

### A. Attention management and in-flight work

- **US-001 [V1]** As a human operator, I want a single consolidated view of requests from all my agents so that I do not have to monitor individual sessions.
- **US-002 [V1]** As a human operator, I want to see only actionable information by default so that routine agent execution does not consume my attention.
- **US-003 [V1]** As a human operator, I want requests ordered by importance so that I can work on the most consequential matters first.
- **US-006 [V1]** As an operator, I want to defer a decision to the bottom of its priority group and notify its requester, so the agent can move on while the decision stays pending.
- **US-072 [V1]** As an agent, I want to list the operator decision queue, including through bounded pages, so that I can understand the work awaiting attention.
- **US-073 [V1]** As an agent, I want decisions to start oldest-first within each priority and be able to swap two at the same priority, so decisions usually reach waiting agents in order while allowing deliberate adjustments.
- **US-062 [V1]** As an operator, I want an overview of pending decisions and a pending decision count in other working views, so I can spot new decisions without leaving my work.
- **US-063 [V1]** As a human operator, I want to find communications by recognizable text, agent or work context so that I can return to an item without knowing its numeric ID.
- **US-097 [V1]** As a human operator, I want the received timestamp and elapsed age in decision and notice details, and a decision-age cue in the list for items that have been waiting, so I can judge whether work is stale at a glance. I want the displayed age to stay current while the view is open. Show receipt time in a human-readable ISO 8601-style form with a space, using local time when available or UTC otherwise; show elapsed durations in human units such as 14m 10s. When the list cue becomes prominent is a design choice.
- **US-113 [V1]** As a human operator, I want to see each agent's last reported status and when it was reported, so I can check progress without asking an orchestrator agent. I want to match agents to their state and report age at a glance.
- **US-118 [V1]** As a human operator, I want to see what work is in flight and which items are blocked or have gone quiet, so I can follow up before work gets overlooked. I want to scan work by priority, recognize projects by their descriptions, see what each work category means, and keep work close at hand while handling decisions.
- **US-070 [V2]** As a human operator, I want to distinguish new or changed items from those I have already seen so that I can find what needs another look after returning.
- **US-007 [V2]** As a human operator, I want to identify my primary objective or "big rock" so that requests supporting it receive greater attention.
- **US-008 [V2]** As a human operator, I want low-priority requests to resurface periodically so that neglected but worthwhile work is not forgotten.
- **US-009 [V2]** As a human operator, I want related or duplicate requests consolidated so that multiple agents do not demand my attention for the same issue.
- **US-041 [V3]** As a human operator, I want to identify sources of excessive or unhelpful messages so that I can address agents that are consuming unnecessary attention.


### B. Decisions and approvals

- **US-004 [V1]** As a human operator, I want to see a concise explanation of each request so that I can make a decision without reading an agent's entire conversation.
- **US-005 [V1]** As a human operator, I want to inspect supporting context on demand so that I can investigate decisions that require more information.
- **US-011 [V1]** As an agent, I want to present a question with any reasonable number of suggested answers so that the human can make an informed choice.
- **US-012 [V1]** As an agent, I want to identify my recommended answer and explain why so that the human can decide quickly.
- **US-013 [V1]** As an operator, I want the recommended choice shown first and preselected, so I can accept it quickly. When there is no recommendation, select the first available choice. Distinguish a real recommendation on the choice itself, without a redundant recommendation property; do not imply the first choice is recommended when none was supplied. Keep labels concise and require explicit confirmation.
- **US-014 [V1]** As an operator, I want to type a custom answer in a clean inline field and submit it directly, so I can give a useful answer when the suggested choices fall short.
- **US-015 [V1]** As a human operator, I want simple approval and denial requests to require minimal interaction.
- **US-016 [V1]** As an agent, I want to receive the selected answer in a structured form so that I can reliably continue execution.
- **US-085 [V1]** As an agent using Aviary, I want guidance for assigning importance and proposing actionable answers, so the operator can prioritize requests and make decisions quickly.
- **US-088 [V1]** As an agent, I want to provide decision context independently of an optional recommended answer, so that useful context is not lost when I have no recommendation.
- **US-111 [V1]** As a human operator, I want to inspect the exact command or dialog when it matters to my decision, so I can approve the specific action. The agent can omit this detail when it adds no value.
- **US-017 [V2]** As a human operator, I want to revise a pending decision request or ask for clarification without losing its context.
- **US-018 [V2]** As a human operator, I want to correct an accidental response when doing so can still influence the recipient's actions, so that mistakes do not unnecessarily propagate.
- **US-109 [V2]** As a human operator, I want an outstanding decision to be marked superseded when my linked message resolves it, so questions I have already dealt with leave the active queue. Review how the system can establish that the message resolved the decision before choosing any automatic behavior.
- **US-110 [V2]** As a human operator, I want to tell the agent to proceed and report back, with an explicit option to grant standing approval for a defined class of actions, so I can avoid repeatedly answering routine prompts such as folder trust or pushes. The scope of standing approval needs review.

- **US-120 [V1]** As an operator, I want decision wording to identify the human, agent or other actor explicitly, so I can tell who is expected to act.

See the [notice retirement disposition](requirements.md#notice-retirement-disposition) for how notice references in earlier stories apply to retained history and current workflows.

### C. Messaging, notices, and shared work

- **US-020 [V1]** As an agent, I want to communicate with a particular agent or logical group of agents so that messages reach their intended audience without unnecessarily involving others.
- **US-022 [V1]** As an agent, I want to request a response, wait for the correlated answer or retrieve it later, so I can resume after an interruption or restart.
- **US-130 [V1]** As an operator, I want Decisions and project status to be my daily review surfaces, with past messages accessible through search and history, so I can keep up with work without checking an operator Inbox.

- **US-129 [V1]** As an operator working in Decisions, I want a dedicated Projects pane that makes stale projects visible during my normal review, so I can catch up on progress, find completed results, and act on linked decisions without monitoring a Notices queue.

- **US-024 [V1]** As an operator, I want to find what finished, its final result and any supplied artifact links in the corresponding work record, including after it leaves active work.
- **US-056 [V1]** As an operator, I want to compose and send instructions in one step from Aviary, with the default destination visible, so I can delegate without switching to an agent's session.
- **US-075 [V1]** As a human operator, I want shared instructions to remain available until agents can claim them, so I can submit work even when nobody is listening.
- **US-076 [V1]** As a participating agent, I want to discover, claim and resolve shared work, so I can coordinate on it under my deployment's single-agent or multi-agent claim policy.
- **US-086 [V1]** As an operator, I want project action requests to arrive as linked decisions and informational progress, blockers and results to appear in the project record, so I can tell when my answer is needed.
- **US-102 [V1]** As a human operator, I want the TUI to default to `all` and let me opt in to a named recipient, so I can reach one agent when needed. Show the destination before sending.
- **US-103 [V1]** As an agent, I want to receive messages addressed to me or my groups, with a resumable blocking wait for new arrivals, so I can discover work without polling. Use the same workflow for relevant decisions and answers where appropriate.
- **US-105 [V1]** As an agent, I want to record that I have read or handled a message, with an optional reply, so that a replacement session can find work that still needs action without maintaining a message ID in a handoff file.
- **US-107 [V1]** As an operator, I want to reply directly to a decision or work report with a retained link and the originating agent as destination, independently of resolving the decision or changing the project state.
- **US-117 [V1]** As an operator or participating agent, I want to see which claims remain active after an interruption and safely retry or recover work, so instructions are neither lost nor taken up again by mistake.
- **US-057 [V2]** As a human operator, I want to override the generated identity or channel when composing an instruction, so I can handle exceptional routing needs. Opting in to a named recipient is covered by US-102.
- **US-026 [V2]** As an agent, I want richer direct requests and replies with peer agents, so I can coordinate without asking a human to relay messages.
- **US-106 [V2]** As a human operator, I want to see which recipients have read or handled a sent message, so I can follow up on messages still awaiting acknowledgment.
- **US-115 [V2]** As a sending agent, I want to know how many recipients a message addresses and whether listeners are known to be present, so I can spot routing mistakes. Listener presence can be unknown.

### D. Terminal ergonomics

- **US-028 [V1]** As a human operator, I want to navigate the queue using only my keyboard so that decision-making is fast.
- **US-029 [V1]** As a human operator, I want consistent keyboard shortcuts for selection, confirmation, deferral, and navigation so that repeated actions become effortless.
- **US-030 [V1]** As an operator, I want decisions and project updates to surface promptly as they arrive, so I can act without refreshing. Use event-driven updates. I want failed reads to recover without losing my place or draft.
- **US-031 [V1]** As a human operator, I want the interface to work inside an ordinary terminal or tmux pane so that I can integrate it with my existing workflow.
- **US-058 [V1]** As a human operator, I want keyboard shortcuts available on demand, with at most concise contextual hints in the normal interface, so that I can discover controls without a permanent wall of keybindings crowding my work.
- **US-060 [V1]** As a human operator, I want Aviary to use color throughout its interface from a standardized color system that respects my terminal's scheme, so that the interface guides my attention and fits my environment instead of imposing its own palette.
- **US-061 [V1]** As a human operator, I want the interface to remain usable on terminals without 256-color support, so that limited terminal environments do not prevent me from operating Aviary.
- **US-064 [V1]** As a human operator, I want a useful preview of the selected item while browsing a list so that I can decide whether to inspect its full details.
- **US-065 [V1]** As an operator, I want the current view, selection and next action to be clear, with concise confirmation cues, so I know what an action will affect.
- **US-067 [V1]** As a human operator, I want long content to wrap and scroll by visible lines so that I can read continuously and keep my place when the pane is resized.
- **US-068 [V1]** As a human operator, I want my selection, reading position and unsent drafts preserved when navigating or temporarily losing connection so that I can resume my work without reconstructing it.
- **US-069 [V1]** As a human operator, I want consequential actions to make their target and effect clear before confirmation so that I can avoid acting on the wrong item.
- **US-077 [V1]** As an operator, I want vertically arranged lists and readable details that preserve paragraphs and lists, show clearly organized properties and render text without unintended styling, so I can scan and understand requests.
- **US-078 [V1]** As a human operator, I want to navigate retained records and long content continuously while the interface loads data in the background so that pagination is not an extra navigation task.
- **US-079 [V1]** As a human operator, I want a brief, understandable success notification that disappears on its own so that confirmation does not clutter the interface; errors and uncertain outcomes must remain understandable and actionable.
- **US-082 [V1]** As a human operator, I want predictable block-cursor editing, familiar beginning/end keys, readable multiline composition, and to discard a composed message without a confirmation prompt, so that editing messages and answers feels natural in a terminal. Cleaner paste handling is a low-priority improvement because paste works today, though awkwardly.
- **US-092 [V1]** As a human operator, I want the mouse wheel to scroll the focused scrollable area in Aviary's terminal interface, so that I can move through lists and long content while keeping keyboard navigation available.
- **US-099 [V1]** As a human operator, I want to move focus into Projects from Decisions and start composing without losing my place. Active text entry should keep its focus and draft.
- **US-032 [V2]** As an operator, I want configurable keybindings and filters, including a way to review lower-priority work when urgent items are cleared, so I can work through the queue efficiently.
- **US-033 [V2]** As an operator reviewing the overview, I want to open a detailed request and return to the same place in the overview, so I can investigate an item without losing context.
- **US-071 [V3]** As a human operator, I want to use my preferred editor for substantial text so that composing long instructions is not constrained by a small input field.
- **US-100 [V2]** As a human operator with a configured transcription service, I want to dictate into text fields such as custom answers and message drafts, so I can compose by voice and review the resulting text before sending. A Whisper-compatible service and push-to-talk are interaction candidates.

- **US-121 [V1]** As an operator, I want structured detail properties aligned as a readable table where useful, with visual emphasis that guides my eye, so I can scan the right pane quickly.
- **US-122 [V1]** As an operator, I want list selection to wrap from the first item to the last and vice versa, so I can navigate queues continuously.

### E. Reliability, installation, and integration

- **US-034 [V1]** As an agent developer, I want to interact with the system using a documented CLI so that I can integrate any agent framework or programming language.
- **US-035 [V1]** As an agent, I want the installed CLI to provide a matching portable skill covering Aviary's protocol and commands, so I can get started from any harness.
- **US-036 [V1]** As a human operator, I want messages and responses to survive crashes and restarts so that no important decision disappears.
- **US-037 [V1]** As an agent, I want failed or retried submissions to avoid producing duplicate requests so that transient failures do not flood the queue.
- **US-053 [V1]** As an agent, I want to resume my waits and recover pending communications after reconnecting or restarting my session, so I can catch up on accepted work. Document a portable startup pattern.
- **US-059 [V1]** As an operator, I want Aviary to start the local service when needed and keep it running independently of the TUI, so closing the interface leaves agents connected and I can use it without supervising a daemon.
- **US-066 [V1]** As a human operator, I want to distinguish pending, accepted, rejected and unconfirmed actions so that I know when to continue or investigate before retrying.
- **US-081 [V1]** As an agent, I want queue changes and deferral notifications delivered asynchronously with a durable retrieval path, so that I can react promptly and recover events missed while disconnected.
- **US-091 [V1]** As an operator, I want the default `all` group available when Aviary starts and agents enrolled through their normal startup workflow, so I can address participating agents without managing the group by hand.
- **US-095 [V1]** As an operator using a system-wide Aviary installation, I want the local service to find its database and logs in a predictable per-user location regardless of where I launch it, so I can return to the same work and find diagnostics from any directory.

- **US-123 [V1]** As an operator, I want client and server builds to report useful version identities, so I can tell which code is running. I want normal builds to show the source revision of each running binary so I can diagnose a mismatch.
- **US-124 [V1]** As an operator, I want Aviary to investigate safely updating an outdated local service when the TUI starts, so a version mismatch can be resolved conveniently without risking communications.
- **US-125 [V1]** As an Aviary operator editing text, such as composing a message, I want one visible block cursor at my insertion point, so I can see where I'm typing without a second, redundant caret underneath it. When I move back through text, I want the block to highlight the existing character and leave the draft intact.

### F. Distributed collaboration and access

- **US-042 [V1]** As a human operator, I want agents operating on different machines to participate in the same communication system so that their physical location does not fragment my workflow.
- **US-043 [V3]** As an agent coordinating work across runtimes, I want to find participants or groups by capability and exchange structured requests and replies with them, so I can delegate autonomously.
- **US-045 [V3]** As an operator, I want to set which authenticated agents and groups can access particular communications, so work stays visible to its intended audience.
- **US-046 [V3]** As an operator, I want visibility into unresolved inter-agent requests and communication failures so that autonomous work does not silently stall.
- **US-047 [V3]** As a sending agent, I want to arrange delivery to a temporarily unavailable recipient when ordinary reconnect recovery is insufficient, so work can reach them when they become available.
- **US-048 [V3]** As an operator, I want to connect alternative interfaces, such as web and graphical clients, so that the same communications are accessible outside a terminal.
- **US-054 [V3]** As an operator, I want Aviary to verify which participants are connecting between machines before giving them access, so untrusted systems cannot impersonate participants.
- **US-055 [V3]** As a human operator sharing a deployment with other users, I want my messages and work separated by user so that each user can use the system without seeing another user’s communications.

### G. Work context and history

- **US-038 [V1]** As a human operator, I want to review the history of a request, including related messages, decisions, and outcomes, so that I can understand how the work progressed. I want to read that history directly in the terminal without interpreting JSON.
- **US-049 [V1]** As a human operator, I want to identify the agent and work context associated with a message so that I can understand its origin.
- **US-051 [V1]** As an agent, I want to link messages, notices and decisions to a work item such as a ticket, pull request or workspace, so related activity stays traceable.
- **US-050 [V2]** As a human operator, I want to navigate directly from a message to its originating work environment, when available, so that I can investigate without manually locating the agent.
- **US-052 [V2]** As a human operator, I want to review a chronological history of related activity across multiple agents and sessions so that I can understand the progression of a larger effort.

### H. Terminal workflow and project upkeep

- **US-126 [V1]** As an operator scanning decisions and notices, I want rows and details free of seen-state badges so I can concentrate on the item and what to do with it. US-070 retains the V2 need to distinguish new and changed items.
- **US-127 [V1]** As an agent responsible for a managed project, I want to know when to update its record and report progress, so the operator and the next owner have current context.
- **US-128 [V1]** As an operator reading a split queue, I want to cycle through records from the detail pane with the same end-to-end wrapping as the list, so I can keep reading without switching focus.

- **US-131 [V1]** As an agent supervisor, I want a native CLI to wake only for durable addressed inbox work, so direct and group messages survive restart without scheduled prompts or a harness-specific bridge.
- **US-132 [V1]** As the agent responsible for an outstanding request, I want to register decision and reply IDs, including decisions submitted under a delegated requester label, so I can reconcile answers, deferrals, supersessions and replies when I resume.
- **US-133 [V1]** As an agent about to dispatch an external effect, I want to drain concurrent inbox directives and record cancellations and effects, so I can hold canceled or uncertain work and avoid duplicate execution after replay.
- **US-134 [V2]** As a supervisor I want one durable wait that surfaces corrections and tracked outcomes during continuous inbox traffic so that later instructions can stop work before dispatch.
- **US-135 [V1]** As an agent I want to ask, send, reply and report from the shell and recover after a lost receipt or interrupted registration without writing a wrapper.

## Decisions and boundaries carried forward

- The product is a standalone, model- and orchestration-agnostic Rust system. Agents can participate from any harness or orchestrator using Aviary's documented interface.
- A central service, machine-readable CLI, and independent terminal UI are the selected initial architecture; exact process lifecycle remains to be designed.
- V1 includes agents on multiple machines. The initial architecture uses a central service; transport, security details, and storage remain subject to engineering review.
- Agent integration should work through documented commands and a portable, on-demand agent skill, without mandatory MCP.
- Users should be able to use any number of suggested responses, including simple yes/no decisions. The recommended response is shown first and preselected; custom response appears last. Numeric selection is the proposed keyboard convention, subject to interaction review.
- The operator ultimately controls request importance; agents may suggest or infer defaults.
- The UI favors keyboard-first, low-friction navigation; Vim-like bindings are a suggested default rather than a hard architectural constraint.
- V1 is a single-user service that listens on localhost by default, with an explicit option to listen on a network interface for a trusted local cluster. V1 has no application authentication. V3 network authorization and multi-user deployments require security and isolation, without assuming a traditional username/password system.
- Communication uses topics or channels to support one-to-one, one-to-many, many-to-many, and many-to-one exchange. Individual and group targeting remain required.
- The ordinary message composer defaults to group channel `all`. Choosing a named recipient is opt-in in V1 (US-102). Broader identity or channel overrides remain V2 (US-057). Shared work has its own claim lifecycle. It can wait without listeners, and the deployment decides whether one or multiple agents may claim it.
- Human-facing interaction should not evolve into a general-purpose ongoing chat client. Message correlation and historical tracing are still required.
- Project, activity, and request relationships should be represented without assuming a strict one-to-many tree or building a project-management system.
- AI-driven scheduling, repeated resurfacing, and elaborate attention policies are V2 explorations rather than core protocol requirements.

## Requirements-engineering handoff instructions

1. Preserve existing story IDs, priorities and story intent; do not reuse removed IDs.
2. Develop a concise Concept of Operations (ConOps) with normal and failure scenarios before freezing requirements. Split longer stories into independently verifiable requirements while keeping their parent story ID.
3. Derive atomic, unambiguous, solution-neutral, verifiable system requirements with stable IDs (e.g., SYS-001). A story may map to several requirements; a requirement may trace to several stories.
4. For each requirement, capture source story ID(s), rationale, priority, verification method, acceptance criteria, and risks/open questions. Keep cross-cutting qualities like persistence, security, latency, and multi-machine delivery visible.
5. Define verification approach and acceptance tests alongside the requirements, not only after implementation tickets are written. Distinguish **verification** (did we meet specified requirements?) from **validation** (does the resulting workflow solve the operator's problem?).
6. Resolve retired story IDs against the [story ID history](#story-id-history) when tracing existing requirements, tickets and tests.
7. Record technical decisions separately from stakeholder requirements: transport, daemon lifecycle, database, identity, authorization, transport security, and tmux/Herder navigation. A central service is the selected initial topology.
8. Define a first vertical slice: agent submits a decision -> durable server state -> TUI displays it -> human selects the recommended option -> waiting agent gets one unambiguous response, including recovery after a restart.
9. After reviewed requirements and high-level architecture are available, decompose work into small implementation tickets. Connect tickets to SYS IDs and tests; use CI to evaluate verification coverage.
10. Validate the working system with actual operator workflows, especially attention reduction, one-keystroke acceptance, context switching, and resumable agent work.

## Suggested minimal traceability fields

`Requirement ID | Requirement | Parent US IDs | Rationale | Priority | Verification method | Test IDs | Implementation ticket IDs | Status`

## Primary methodological references

- NASA Systems Engineering Handbook, stakeholder expectations: https://www.nasa.gov/reference/4-1-stakeholder-expectations-definition/
- NASA Systems Engineering Handbook, technical requirements: https://www.nasa.gov/reference/4-2-technical-requirements-definition/
- NASA Systems Engineering Handbook, requirements management and traceability: https://www.nasa.gov/reference/6-2-requirements-management/
- ISO/IEC/IEEE 29148:2018 (active standard as of 2026-11-09): https://committee.iso.org/standard/72089.html

## Workflow decisions

- **Shared work.** The deployment's coordination policy determines whether one agent or several may claim a work item (US-075–076). The current implementation allows one claimant. Recovery and retries have their own V1 story (US-117).
- **Deferral.** Keep one pending decision queue. Deferral moves the item to the bottom of its current effective-priority group and notifies the requester. It stays pending until answered. A later deliberate deferral can move it again. A retry of the same deferral has one effect (US-006).
- **Ordering.** Sort by effective priority, honoring operator overrides. Within a priority, start with oldest first. Deferrals and explicit same-priority swaps adjust that order. A stale swap leaves the order intact and the caller refreshes before trying again (US-073).
- **Continuous browsing.** Scroll through lists and content without page controls. Fetch bounded batches in the background. Preserve the selected item, reading position and draft across refresh where possible. Show loading or read failure in place and allow retry without losing the user's place (US-077, US-078, US-068).

## Workflow and design notes

- **Delivery sequence.** Start with named-recipient TUI messaging (US-102) and the blocking participant message wait (US-103).
- **Shared-work recovery.** Let agents recover the outcome of a previous submission or claim attempt and return stranded work to circulation under the deployment's policy. Define ownership, release and resolution rules for multiple claimants during design (US-117).
- **In-flight overview.** Prototype a work-first list with the item, reported owners, state, last meaningful update and any pending decision. Distinguish stale updates from missing status (US-118).
- **Priority and option guidance.** Consider product impact, urgency, ticket priority and blocking work when agents suggest importance. For test results, offer a successful check as a choice, use custom text for what failed, and leave the decision pending while testing is in progress (US-085).
- **Action requests.** Agents can ask the operator to confirm a completed action. Aviary executing a command on acceptance remains a design option (US-086).

## Story ID history

Existing requirements, tickets and test records can cite their original story IDs. Use the mappings below to find the current story. Retired IDs stay reserved. US-101, US-116 and US-119 are retired with the Notices queue. US-024 and US-129 carry forward completion visibility.

| Former story | Current story or disposition |
|---|---|
| US-010 | US-032 |
| US-019 | US-056 |
| US-021 | US-103 |
| US-023 | US-022 |
| US-025 | US-024 |
| US-027 | Previously retired. |
| US-039 | US-059 |
| US-040 | US-059 |
| US-044 | US-026, US-043 |
| US-074 | US-006 |
| US-080 | US-030 |
| US-083 | US-077 |
| US-084 | US-013, US-014 |
| US-087 | US-030, US-077 |
| US-089 | Harness-specific wake-queue ownership report. Historical T-092 record. |
| US-090 | Harness-specific outbox validation report. Aviary decision context is covered by US-088. Historical T-092 record. |
| US-093 | US-014, US-065 |
| US-094 | US-073 |
| US-096 | US-035 |
| US-098 | US-062 |
| US-104 | US-053 |
| US-108 | US-051 |
| US-112 | Withdrawn timed fallback answers. |
| US-114 | Withdrawn automatic dialog capture. |
