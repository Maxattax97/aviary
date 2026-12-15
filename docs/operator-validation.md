# Representative operator validation plan

**Status: prepared, not run.** The scenarios below reflect the current local workflow; this plan is not evidence of representative operator acceptance. A representative operator and a facilitator should review the scenario and the supported platform before running it. Record actual observations and unresolved findings in [verification](verification.md); do not substitute the automated pseudo-terminal tests for a human session.

## Setup

Use an isolated test database and a service on loopback or an explicitly trusted test network. Record the Aviary commit, OS, terminal and tmux versions if used, pane dimensions, and whether participants and service are on separate machines. For the default-compose scenario, the facilitator provisions `all` with `operator` and two distinct agent labels; use fresh submission identities and an activity reference unique to the session. The [CLI reference](cli.md) gives the exact operation shapes and retry rules. Keep session data non-sensitive and record observations without participant identifiers unless needed and agreed.

Observe a clean local launch without separately starting a service, close the interface, and reopen it with the same state. Record any setup assistance. Use a disposable working directory and an available loopback port; record the address and stop the session service afterward. A process started for the exercise must be identified before it is stopped.

Use real agent workflows where available. If the facilitator simulates an agent or uses a waiting CLI as a stand-in, record that fact: the session can demonstrate the operator interface but cannot establish that a real agent resumed useful work. Keep the facilitator's expected answers and test setup out of the operator's view until after the tasks.

## Comparable work

Prepare two equivalent, low-risk task sets, each with two agents. In each set, one agent requests a timely approval with a recommendation and reason; the other supplies a lower-priority decision with an explanation and context that the operator must inspect before choosing. Include a second pending request at the lower importance as a queue-order sentinel, an ordinary progress message and a completion result, each with distinct, recognizable content. Submit the sentinel after the lower-priority request so its position makes the deferral observable; keep it unanswered during that check. Use different content in the two sets so that a remembered answer does not determine the second task. Agree the expected correct responses with the facilitator beforehand, without assuming a timing threshold.

Run one set using the operator's normal way of monitoring agent sessions and the other using Aviary. If more than one session is possible, alternate the order to reduce learning effects. Record the baseline workflow, differences between task sets, interruptions, and whether agents are real or simulated. This is a small comparative observation, not a statistically representative performance study.

## Aviary session

1. With the interface open, have both agents submit the prepared decisions, the routine message, and the project result. The operator identifies what requires action and chooses the higher-priority request. The facilitator confirms no answer was submitted merely by display or navigation.
2. The operator reads the recommendation and reason, accepts the intended recommended answer, and the requesting agent retrieves the structured response and continues its work. Record the number of confirmation actions after the request is in focus, any unintended action, and what the agent actually did after receiving the answer.
3. The operator inspects the other request's context, defers it, closes and reopens the interface, finds it still pending in the decision queue, and submits the intended answer. Verify that deferral moved it to the bottom of its importance group and that the requester can retrieve the deferral event. The agent retrieves the response after a requester interruption or restart. Record whether the operator could find the deferred work and whether the response enabled continuation.
4. The operator finds the ordinary message through retained search and history, finds the completed project and inspects its final result, and sends an instruction by entering only its text and confirming the default `all` group destination. Verify the other channel members retrieve the instruction, including an orchestrator agent if one participates. Record any confusion between decisions, messages and project updates.
5. Use the overview, search and preview to find a known item by text or agent, inspect it and return to the prior work. Record whether the view, selection, action target and outcome are clear and whether the operator loses place or a draft.
6. Read long content and resize the pane; record the effect on reading position, wrapping and legibility.
7. Find the shortcut help without coaching, open and dismiss it while preserving a draft, and record whether concise hints are sufficient. Repeat relevant navigation in each terminal and pane configuration proposed for support, including tmux where applicable. Record any clipped content, inaccessible controls, keyboard-only difficulties, color contrast or recognition problems, reliance on color alone, or reliance on facilitator help. Include supported basic-color and monochrome configurations when available. Do not interpret a single pane size as a general support guarantee.

Give the operator the same task goals for both workflows. Avoid coaching individual keys during the timed or observed portion; note any documentation or assistance used. A facilitator may stop or correct the session if it cannot proceed, recording the interruption and result rather than silently treating the task as passed.

## Observation record

For each task set, record task completion and errors, time to identify and answer actionable requests, number of agent-session or window switches, requests deferred and recovered, confirmation actions, agent response and actual continuation, and messages or completion results missed or mistaken for decisions. Capture operator comments on confidence, attention, context switching and friction. Note order effects, any deviations, environment limitations and whether the same operator performed both sets. Use times and counts as observations; no latency or improvement threshold has been approved.

Summarize the operator's assessment and each unresolved issue with severity, reproduction conditions and a proposed next action. Review findings and agree acceptance thresholds and the platform matrix with the stakeholder before claiming V1 acceptance. Separately run the requirement tests and the two-machine and OS-crash checks; this session does not establish those results.

## Additional V1 validation scenarios

Run these scenarios once the relevant slices can be exercised. Use real agents in at least two different harnesses if available and record any simulated behavior.

- **Directed messages and recovery.** Have the operator send a routine instruction through the default group and then select one named agent for a different instruction. Interrupt that agent's session and let the new session recover. Record whether the operator predicted both destinations and whether the agent carried out the intended work after recovery.
- **Stranded shared work.** Interrupt a claimant while another participant is available. Have the operator identify the stranded claim and recover it. In multiple-claimant mode, check whether the operator can tell which other claims remain active and what still needs completion.
- **In-flight awareness.** Prepare fresh, blocked, stale and missing-status items. Ask the operator to identify which item needs follow-up and why, then find its pending decision or responsible agent. Record time, agent-session switches, missed work and incorrect inferences about missing reports.

Before running the session, agree which mistakes make each workflow unacceptable and what improvement over the operator's normal workflow would count as success.

## Project triage and follow-up

Start the session in Decisions with a mix of fresh, blocked, stale and
unreported projects, including a stale project outside the first pane page.
Have the operator identify stale work without leaving Decisions, explain the
difference between blocked and stale, and use the Projects pane to open a
linked action request. Ask the operator to find a completed project and recover
its final result, then reply to a work report and locate the exchange in history.

Repeat in a narrow monochrome terminal. Record missed projects, incorrect
freshness interpretations, unsuccessful result lookups and any loss of
decision selection or draft. Exercise a project read failure during review.
These scenarios cover T-154 and T-165–168.

During T-169 validation, ask the operator to identify a project update and an
action request directly from Decisions, then recover a known message and reply
in its retained exchange. Record any missed action requests and unsuccessful
message retrieval or reply.
