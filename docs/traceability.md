# Requirements traceability matrix

**Status:** Consolidated requirements and architecture direction approved; full planned acceptance tests remain open. First-slice tickets, complete requirement outlines and partial evidence are in [tickets](tickets.md). Source: [user stories](user-stories.md). Resolve merged and retired IDs in the [story ID history](user-stories.md#story-id-history). Requirement details, rationale and acceptance criteria are in [requirements](requirements.md); test approach is in [verification](verification.md).

## Requirements to stories and verification

| Requirement | Originating stories | Release | Planned verification | Ticket | Status |
|---|---|---|---|---|---|
| SYS-001 | US-001, US-002 | V1 | T-001 (test) | SL-03, V1-01 | Partial / full acceptance not run |
| SYS-002 | US-003 | V1 | T-002 (test) | V1-02 | Draft / not run |
| SYS-003 | US-004 | V1 | T-003 (inspection/test) | V1-03 | Draft / not run |
| SYS-004 | US-005 | V1 | T-004 (test) | V1-03 | Draft / not run |
| SYS-005 | US-006 | V1 | T-005 (test) | V1-04 | Repeated deferral and retry exercised at storage level; service, terminal and revision-bound acceptance open |
| SYS-006 | US-011, US-014 | V1 | T-006 (test) | V1-05 | Draft / not run |
| SYS-007 | US-012 | V1 | T-007 (test) | SL-03, V1-05 | Partial / full acceptance not run |
| SYS-008 | US-013 | V1 | T-008 (test) | SL-03, V1-06 | Partial / full acceptance not run |
| SYS-009 | US-014 | V1 | T-009 (test) | V1-06 | Draft / not run |
| SYS-010 | US-015, US-028, US-029 | V1 | T-010 (test) | V1-06 | Draft / not run |
| SYS-011 | US-016 | V1 | T-011 (test) | SL-02, SL-04, V1-06 | Partial / full acceptance not run |
| SYS-012 | US-056, US-020 | V1 | T-012 (test) | V1-09 | Default group workflow locally exercised; direct/group CLI retained |
| SYS-013 | US-020 | V1 | T-013 (test) | V1-08 | Draft / not run |
| SYS-014 | US-103 | V1 | T-014 (test) | V1-08 | Draft / not run |
| SYS-015 | US-022 | V1 | T-015 (test) | SL-04, SL-05, V1-10 | Partial / full acceptance not run |
| SYS-016 | US-022 | V1 | T-016 (test) | SL-02, SL-04, SL-05, V1-10 | Partial / full acceptance not run |
| SYS-017 | US-024 | V1 | T-017 (test) | — | Retired with Notices queue; historical evidence only |
| SYS-018 | US-024 | V1 | T-018 (test) | — | Retired with Notices queue; historical evidence only |
| SYS-019 | US-028 | V1 | T-019 (test) | V1-12 | Draft / not run |
| SYS-020 | US-029 | V1 | T-020 (test) | V1-12 | Draft / not run |
| SYS-021 | US-030 | V1 | T-021 (test) | SL-03, V1-13 | Partial / full acceptance not run |
| SYS-022 | US-031 | V1 | T-022 (demonstration) | V1-12, V1-22 | Draft / not run |
| SYS-023 | US-034 | V1 | T-023 (inspection/test) | SL-02, V1-14 | Partial / full acceptance not run |
| SYS-024 | US-035 | V1 | T-024 (inspection/demonstration) | V1-14 | Draft / not run |
| SYS-025 | US-036 | V1 | T-025 (test) | SL-01, SL-05, V1-15 | Partial / full acceptance not run |
| SYS-026 | US-037 | V1 | T-026 (test) | SL-01, SL-05, V1-15 | Partial / full acceptance not run |
| SYS-027 | US-038 | V1 | T-027 (test) | V1-17 | Draft / not run |
| SYS-028 | US-059 | V1 | T-028 (test) | SL-03, SL-05, V1-18 | Partial / full acceptance not run |
| SYS-029 | US-059 | V1 | T-029 (demonstration) | V1-18 | Local existing-toolchain evidence; clean-OS demonstration open |
| SYS-030 | US-042 | V1 | T-030 (test) | SL-05, V1-19 | Partial / full acceptance not run |
| SYS-031 | US-049 | V1 | T-031 (test) | V1-20 | Draft / not run |
| SYS-032 | US-051 | V1 | T-032 (test) | V1-20 | Draft / not run |
| SYS-033 | US-053 | V1 | T-033 (test) | V1-21 | Draft / not run |
| SYS-034 | US-054 | V3 | T-034 (test) | L-13 | Deferred / not run |
| SYS-035 | US-045 | V3 | T-035 (test) | L-14 | Deferred / not run |
| SYS-036 | US-016, US-036, US-037 | V1 | T-036 (test) | SL-02, V1-16 | Local T-036 passes eight-client race; `get`, history, a waiter restarted before answer, and a fresh waiter after service-process restart agree; broader V1-16 acceptance remains open |
| SYS-037 | US-055 | V3 | T-037 (test) | L-15 | Deferred / not run |
| SYS-038 | US-003; stakeholder clarification | V1 | T-038 (test) | V1-02 | Draft / not run |
| SYS-039 | Stakeholder platform constraint | V1 | T-039 (demonstration) | V1-22 | Draft / not run |
| SYS-040 | US-020, US-103; stakeholder clarification | V1 | T-040 (test) | V1-07 | Draft / not run |
| SYS-041 | US-037; stakeholder clarification | V1 | T-041 (test) | SL-01, V1-15 | Local T-041 passes changed question/options conflict and original-request comparison before/after service-process restart; broader V1-15 remains open |
| SYS-042 | US-037; stakeholder clarification | V1 | T-042 (test) | SL-01, V1-15 | Partial / full acceptance not run |
| SYS-043 | Stakeholder deployment constraint | V1 | T-043 (test) | SL-02, SL-05, V1-19 | Partial / full acceptance not run |
| SYS-044 | US-042; stakeholder clarification | V1 | T-044 (test) | SL-02, SL-05, V1-19 | Partial / full acceptance not run |
| SYS-045 | US-056 | V1 | T-045 (test) | V1-09 | Local group and lost-ack retry checks |
| SYS-046 | US-058, US-029 | V1 | T-046 (test) | V1-12 | Local help and draft checks; platform matrix open |
| SYS-047 | US-059 | V1 | T-047 (test) | V1-18 | Local isolated-port startup evidence; broader acceptance open |
| SYS-048 | US-060 | V1 | T-048 (test) | V1-22 | Local terminal evidence recorded. Full acceptance open |
| SYS-049 | US-061, US-060 | V1 | T-049 (test) | V1-22 | Local terminal evidence recorded. Full acceptance open |
| SYS-050 | US-062 | V1 | T-050 (test) | V1-24 | Local snapshot and terminal evidence; broader acceptance open |
| SYS-051 | US-063 | V1 | T-051 (test) | V1-25 | Local message-search and terminal evidence; broader acceptance open |
| SYS-052 | US-064 | V1 | T-052 (test) | V1-26 | Local tmux preview evidence; broader acceptance open |
| SYS-053 | US-065, US-058 | V1 | T-053 (test) | V1-27 | Local view and selection checks; broader validation open |
| SYS-054 | US-066 | V1 | T-054 (test) | V1-28 | Local outcome and lost-ack checks; broader validation open |
| SYS-055 | US-067 | V1 | T-055 (test) | V1-29 | Local Unicode resize evidence; broader acceptance open |
| SYS-056 | US-068 | V1 | T-056 (test) | V1-30 | Local draft and interruption evidence; broader acceptance open |
| SYS-057 | US-069 | V1 | T-057 (test) | V1-31 | Local target and concurrent-answer checks; broader validation open |
| SYS-058 | US-072 | V1 | T-058 | P-01 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-059 | US-073 | V1 | T-059 | P-01 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-060 | US-073, US-069 | V1 | T-060 | P-01 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-061 | US-075 | V1 | T-061 | P-03 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-062 | US-076; decision 16 | V1 | T-062 | P-03 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-063 | US-076; decision 16 | V1 | T-063 | P-03 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-064 | US-064, US-065, US-077 | V1 | T-064 | P-04 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-065 | US-067, US-078 | V1 | T-065 | P-04 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-066 | US-066, US-079 | V1 | T-066 | P-05 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-067 | US-056, US-069 | V1 | T-067 | P-05 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-068 | US-006 | V1 | T-068 | P-02 | Local evidence recorded in ticket and verification plan. Full acceptance open |
| SYS-069 | US-003, US-072, US-073 | V1 proposed | T-069 (test) | P-01 | Local FIFO and swap evidence. Recheck the combined order and restart scenario |
| SYS-070 | US-030, US-081 | V1 proposed | T-070 (test) | P-06 | Partial local evidence; broader saturation and remote validation open |
| SYS-071 | US-053, US-030, US-081 | V1 proposed | T-071 (test) | P-06 | Partial local restart and reconciliation evidence |
| SYS-072 | US-118; prior project overview decision | V1 | T-072 | P-08 | Local project evidence recorded. Full acceptance open |
| SYS-073 | US-051, US-118; prior project overview decision | V1 | T-073 | P-08 | Local project evidence recorded. Full acceptance open |
| SYS-074 | US-003, US-118; prior project overview decision | V1 | T-074 | P-08 | Local project evidence recorded. Full acceptance open |
| SYS-075 | US-082 | V1 proposed | T-083 (test) | P-09.1 | Proposed; interaction and paste priority need review |
| SYS-076 | US-077 | V1 proposed | T-084 (test) | P-09.1 | Proposed; Markdown subset and terminal limits open |
| SYS-077 | US-077 | V1 proposed | T-085 (test) | P-09.2 | Proposed; compact properties and time format open |
| SYS-078 | US-013, US-014 | V1 | T-086 | P-09.3 | Local terminal and guidance examples exercised; representative review open |
| SYS-079 | US-086 | V1 proposed | T-087 (test) | P-09.4 | Service separation and mixed-attention terminal checks passed locally; representative review open |
| SYS-080 | US-013, US-085 | V1 proposed | T-088 (inspection/test) | P-09.3 | Local terminal and guidance examples exercised; representative review open |
| SYS-081 | US-030 | V1 proposed | T-089 (test) | P-09.5 | Proposed; latency bound not selected |
| SYS-082 | US-077 | V1 proposed | T-090 (test) | P-09.2 | Proposed; reported defect not reproduced |
| SYS-083 | US-088 | V1 | T-091 | P-09.4 | Local protocol and TUI evidence. Full acceptance open |
| SYS-084 | US-056, US-091 | V1 | T-093 | P-09.6 | Startup and enrollment exercised locally with fresh and predecessor databases. Operator acceptance open. |
| SYS-085 | US-092; SYS-019, SYS-020, SYS-022, SYS-064, SYS-065, SYS-067 | V1 proposed | T-094 (demonstration/test) | V1-32 | Proposed baseline; direct PTY and tmux 3.8 synthetic SGR evidence; physical terminal support and operator validation open |
| SYS-086 | US-102 | V1 | T-095 | P-10.3 | Local terminal integration; broader acceptance open |
| SYS-087 | US-103 | V1 | T-096 | P-10.1 | Local CLI and controlled idle-read evidence; broader acceptance open |
| SYS-088 | US-103, US-053 | V1 | T-097 | P-10.2 | Local restart and controlled boundary evidence; remote and broader acceptance open |
| SYS-089 | US-053 | V1 | T-098 | P-10.4 | Portable example exercised locally; broader agent acceptance open |
| SYS-090 | US-105 | V1 | T-099 | P-11.1 | Local recipient-state and restart evidence; broader acceptance open |
| SYS-091 | US-105 | V1 | T-100 | P-11.2 | Local atomic handling, linked reply and retry evidence; broader acceptance open |
| SYS-092 | US-107 | V1 | T-101 | P-11.3 | Local terminal and retained-link evidence; broader acceptance open |
| SYS-093 | US-076, US-117 | V1 | T-102 | P-12.1 | Local policy and concurrency evidence; broader acceptance open |
| SYS-094 | US-117 | V1 | T-103 | P-12.2 | Local restart and claim inspection evidence; broader acceptance open |
| SYS-095 | US-117 | V1 | T-104 | P-12.2 | Local lost-ack retry evidence; broader acceptance open |
| SYS-096 | US-117 | V1 | T-105 | P-12.3 | Local targeted recovery and fencing evidence; broader acceptance open |
| SYS-097 | US-113 | V1 | T-106 | P-13.1 | Local status report and terminal evidence; broader validation open |
| SYS-098 | US-118 | V1 | T-107 | P-13.2 | Local project, shared and independent work workflows exercised; representative and remote acceptance open |
| SYS-099 | US-118 | V1 | T-108 | P-13.3 | Local project, shared and independent work workflows exercised; representative and remote acceptance open |
| SYS-100 | US-097 | V1 | T-109 | P-14.1 | Local migration, retry, live advancing ages and queue ordering exercised; broader acceptance open |
| SYS-101 | US-062 | V1 | T-110 | P-14.2 | Service and live terminal count, failure and reconnect locally exercised; broader acceptance open |
| SYS-102 | US-099 | V1 | T-111 | P-14.3 | Local primary-view and text-entry PTY workflow passed; broader operator review open |
| SYS-103 | US-101 | V1 | T-112 | — | Retired with Notices queue; historical evidence only |
| SYS-104 | US-095 | V1 | T-113 | P-15.1 | Path resolution, guard and local startup integration exercised; broader acceptance open |
| SYS-105 | US-095 | V1 | T-114 | P-15.1 | Offline backup and conflict locally tested; live upgrade and broader acceptance open |
| SYS-106 | US-035 | V1 | T-115 | P-15.2 | Isolated binary and installed examples exercised locally; broader platform acceptance open |
| SYS-107 | US-111 | V1 | T-116 | P-14.5 | Protocol, renderer and terminal inspection locally exercised; broader acceptance open |
| SYS-108 | US-007 | V2 | T-117 | L-01.1 | Planned / not run |
| SYS-109 | US-008 | V2 | T-118 | L-01.2 | Locally exercised; broader clock, remote and operator acceptance open |
| SYS-110 | US-009 | V2 | T-119 | L-01.3 | Grouped service and terminal locally exercised; broader acceptance open |
| SYS-111 | US-017 | V2 | T-120 | L-02 | Planned / not run |
| SYS-112 | US-018 | V2 | T-121 | L-03 | Service and recipient discovery locally exercised; terminal and broader acceptance open |
| SYS-113 | US-026 | V2 | T-122 | L-04 | Two-agent service exchange locally exercised; broader failure, remote and agent acceptance open |
| SYS-114 | US-032 | V2 | T-123 | L-05.1 | Planned / not run |
| SYS-115 | US-032 | V2 | T-124 | L-05.2 | Local tmux filtering, paging and clearing plus one old-service case exercised; failure races and broader acceptance open |
| SYS-116 | US-033 | V2 | T-125 | L-05.3 | Linked pending decisions and position recovery exercised in local terminal workflows; full scope and operator acceptance open |
| SYS-117 | US-050 | V2 | T-126 | L-06 | Planned / not run |
| SYS-118 | US-052 | V2 | T-127 | L-07 | Planned / not run |
| SYS-119 | US-057 | V2 | T-128 | L-16 | Planned / not run |
| SYS-120 | US-070 | V2 | T-129 | L-17 | Storage and service prototype locally exercised; live terminal and broader acceptance open |
| SYS-121 | US-071 | V3 | T-130 | L-18 | Planned / not run |
| SYS-122 | US-100 | V2 | T-131 | L-19 | Planned / not run |
| SYS-123 | US-106 | V2 | T-132 | L-20.1 | Recipient states and history view locally exercised; broader acceptance open |
| SYS-124 | US-109 | V2 | T-133 | L-21.1 | Local supersession, conflict and compatibility workflows exercised; broader acceptance open |
| SYS-125 | US-110 | V2 | T-134 | L-21.2 | Planned / not run |
| SYS-126 | US-115 | V2 | T-135 | L-20.2 | Direct and group acknowledgment counts locally exercised; broader acceptance open |
| SYS-127 | US-115 | V2 | T-136 | L-20.2 | Unknown presence locally reported; known-presence evidence remains open |
| SYS-128 | US-116 | V2 | T-137 | — | Retired with Notices queue; historical evidence only |
| SYS-129 | US-041 | V3 | T-138 | L-09.1 | Planned / not run |
| SYS-130 | US-043 | V3 | T-139 | L-10.1 | Self-reported discovery exercised locally; availability and cross-runtime acceptance open |
| SYS-131 | US-043 | V3 | T-140 | L-10.2 | Planned / not run |
| SYS-132 | US-046 | V3 | T-141 | L-09.2 | Planned / not run |
| SYS-133 | US-047 | V3 | T-142 | L-11 | Planned / not run |
| SYS-134 | US-048 | V3 | T-143 | L-12 | Planned / not run |
| SYS-135 | US-076, US-117 | V1 | T-144 | P-12.4 | Local completion/recovery race evidence; operator review open |

| SYS-136 | US-121 | V1 | T-145 | P-16.1 | Normal/narrow color and monochrome locally exercised; representative operator acceptance open |
| SYS-137 | US-013 | V1 | T-146 | P-16.2 | Recommendation presentation and explicit confirmation locally exercised; representative acceptance open |
| SYS-138 | US-097 | V1 | T-147 | P-16.3 | Controlled formatting and local live redraw passed; broader platform and operator acceptance open |
| SYS-139 | US-119 | V1 | T-148 | — | Retired with Notices queue; historical evidence only |
| SYS-140 | US-122 | V1 | T-149 | P-16.5 | Choice, project, queue, group, search and work state covered; local tmux search, queue and work paging exercised; live cancellation and broader acceptance open |
| SYS-141 | US-123 | V1 | T-150 | P-16.6 | Build metadata and CLI/overview paths implemented; differing builds, compatibility and live terminal acceptance open |
| SYS-142 | US-120 | V1 | T-151 | P-16.7 | Installed example and unchanged custom answer locally exercised; representative guidance review open |
| SYS-143 | US-124 | V1 | T-152 | P-16.8 | Source investigation and conservative fallback documented against bc4e396; criterion audit and acceptance open |
| SYS-144 | US-125, US-082 | V1 | T-153 | P-16.9 | Composer and custom-answer cursor exercised locally; remaining editors and acceptance open |

| SYS-145 | US-118, US-129 | V1 | T-154 | P-17.1 | Projects pane exercised locally with a stale project beyond page one and narrow terminal navigation. Broader operator acceptance OPEN. |
| SYS-146 | US-113 | V1 | T-155 | P-17.2 | Planned |
| SYS-147 | US-030 | V1 | T-156 | P-17.3 | Planned |
| SYS-148 | US-118 | V1 | T-157 | P-17.4 | Planned |
| SYS-149 | US-118 | V1 | T-158 | P-17.5 | Planned |
| SYS-150 | US-126 | V1 | T-159 | P-17.6 | Queue and grouped requester badges removed; offline rendering exercised, live and persistence acceptance open |
| SYS-151 | US-107 | V1 | T-160 | P-17.7 | Planned |
| SYS-152 | US-123 | V1 | T-161 | P-17.8 | Planned |
| SYS-153 | US-127 | V1 | T-162 | P-17.9 | Planned |
| SYS-154 | US-038 | V1 | T-163 | P-17.10 | Planned |
| SYS-155 | US-128 | V1 | T-164 | P-17.11 | Planned |
| SYS-156 | US-024, US-129 | V1 | T-165 | P-18.1 | Completed project, shared and independent results exercised locally. Broader acceptance OPEN. |
| SYS-157 | US-086, US-129 | V1 | T-166 | P-18.2 | Atomic association, identical retry and project-to-decision navigation exercised locally. Broader acceptance OPEN. |
| SYS-158 | US-024, US-129 | V1 | T-167 | P-18.4 | Legacy receipt recovery, retirement error, history and separate delivery failure view exercised locally. Broader acceptance OPEN. |
| SYS-159 | US-107, US-129 | V1 | T-168 | P-18.3 | Authored project result reply and retained link exercised locally through restart. Broader acceptance OPEN. |
| SYS-160 | US-130 | V1 | T-169 | P-18.5 | Operator queue cutover, retained message reply and agent delivery exercised locally. Broader acceptance OPEN. |

| SYS-161 | US-131, US-103, US-053 | V1 | T-170 | P-19.1 | Isolated CLI exercised |
| SYS-162 | US-131, US-133, US-053 | V1 | T-171 | P-19.1 | Isolated CLI exercised |
| SYS-163 | US-132, US-016, US-022, US-053 | V1 | T-172 | P-19.2 | Isolated CLI exercised |
| SYS-164 | US-133, US-132 | V1 | T-173 | P-19.3 | Isolated CLI exercised |
| SYS-165 | US-131, US-132, US-133, US-053 | V1 | T-174 | P-19.4 | Installed skill and isolated workflow exercised |
| SYS-166 | US-134 | V2 | T-175 | P-19.5 | Isolated workflow, operational acceptance open |
| SYS-167 | US-135 | V1 | T-176 | P-19.6 | Local CLI and installed skill, live acceptance open |

## Stories to requirements

Every active story traces to at least one requirement. Requirements inherited from earlier work can support later releases without changing their existing release assignment.

| Story | Release | Requirements |
|---|---|---|
| US-001 | V1 | SYS-001 |
| US-002 | V1 | SYS-001 |
| US-003 | V1 | SYS-002, SYS-038, SYS-069, SYS-074 |
| US-004 | V1 | SYS-003 |
| US-005 | V1 | SYS-004 |
| US-006 | V1 | SYS-005, SYS-068 |
| US-007 | V2 | SYS-108 |
| US-008 | V2 | SYS-109 |
| US-009 | V2 | SYS-110 |
| US-011 | V1 | SYS-006 |
| US-012 | V1 | SYS-007 |
| US-013 | V1 | SYS-008, SYS-078, SYS-080, SYS-137 |
| US-014 | V1 | SYS-006, SYS-009, SYS-078 |
| US-015 | V1 | SYS-010 |
| US-016 | V1 | SYS-011, SYS-036 |
| US-017 | V2 | SYS-111 |
| US-018 | V2 | SYS-112 |
| US-020 | V1 | SYS-012, SYS-013, SYS-040 |
| US-022 | V1 | SYS-015, SYS-016 |
| US-024 | V1 | SYS-156, SYS-158 |
| US-026 | V2 | SYS-113 |
| US-028 | V1 | SYS-010, SYS-019 |
| US-029 | V1 | SYS-010, SYS-020, SYS-046 |
| US-030 | V1 | SYS-021, SYS-070, SYS-071, SYS-081, SYS-147 |
| US-031 | V1 | SYS-022 |
| US-032 | V2 | SYS-114, SYS-115 |
| US-033 | V2 | SYS-116 |
| US-034 | V1 | SYS-023 |
| US-035 | V1 | SYS-024, SYS-106 |
| US-036 | V1 | SYS-025, SYS-036 |
| US-037 | V1 | SYS-026, SYS-036, SYS-041, SYS-042 |
| US-038 | V1 | SYS-027, SYS-154 |
| US-041 | V3 | SYS-129 |
| US-042 | V1 | SYS-030, SYS-044 |
| US-043 | V3 | SYS-130, SYS-131 |
| US-045 | V3 | SYS-035 |
| US-046 | V3 | SYS-132 |
| US-047 | V3 | SYS-133 |
| US-048 | V3 | SYS-134 |
| US-049 | V1 | SYS-031 |
| US-050 | V2 | SYS-117 |
| US-051 | V1 | SYS-032, SYS-073 |
| US-052 | V2 | SYS-118 |
| US-053 | V1 | SYS-033, SYS-071, SYS-088, SYS-089 |
| US-054 | V3 | SYS-034 |
| US-055 | V3 | SYS-037 |
| US-056 | V1 | SYS-012, SYS-045, SYS-067, SYS-084 |
| US-057 | V2 | SYS-119 |
| US-058 | V1 | SYS-046, SYS-053 |
| US-059 | V1 | SYS-028, SYS-029, SYS-047 |
| US-060 | V1 | SYS-048, SYS-049 |
| US-061 | V1 | SYS-049 |
| US-062 | V1 | SYS-050, SYS-101 |
| US-063 | V1 | SYS-051 |
| US-064 | V1 | SYS-052, SYS-064 |
| US-065 | V1 | SYS-053, SYS-064 |
| US-066 | V1 | SYS-054, SYS-066 |
| US-067 | V1 | SYS-055, SYS-065 |
| US-068 | V1 | SYS-056 |
| US-069 | V1 | SYS-057, SYS-060, SYS-067 |
| US-070 | V2 | SYS-120 |
| US-071 | V3 | SYS-121 |
| US-072 | V1 | SYS-058, SYS-069 |
| US-073 | V1 | SYS-059, SYS-060, SYS-069 |
| US-075 | V1 | SYS-061 |
| US-076 | V1 | SYS-062, SYS-063, SYS-093, SYS-135 |
| US-077 | V1 | SYS-064, SYS-076, SYS-077, SYS-082 |
| US-078 | V1 | SYS-065 |
| US-079 | V1 | SYS-066 |
| US-081 | V1 | SYS-070, SYS-071 |
| US-082 | V1 | SYS-075, SYS-144 |
| US-085 | V1 | SYS-080 |
| US-086 | V1 | SYS-079, SYS-157 |
| US-088 | V1 | SYS-083 |
| US-091 | V1 | SYS-084 |
| US-092 | V1 | SYS-085 |
| US-095 | V1 | SYS-104, SYS-105 |
| US-097 | V1 | SYS-100, SYS-138 |
| US-099 | V1 | SYS-102 |
| US-100 | V2 | SYS-122 |
| US-102 | V1 | SYS-086 |
| US-103 | V1 | SYS-014, SYS-040, SYS-087, SYS-088 |
| US-105 | V1 | SYS-090, SYS-091 |
| US-106 | V2 | SYS-123 |
| US-107 | V1 | SYS-092, SYS-151, SYS-159 |
| US-109 | V2 | SYS-124 |
| US-110 | V2 | SYS-125 |
| US-111 | V1 | SYS-107 |
| US-113 | V1 | SYS-097, SYS-146 |
| US-115 | V2 | SYS-126, SYS-127 |
| US-117 | V1 | SYS-093, SYS-094, SYS-095, SYS-096, SYS-135 |
| US-118 | V1 | SYS-072, SYS-073, SYS-074, SYS-098, SYS-099, SYS-145, SYS-148, SYS-149 |

| US-120 | V1 | SYS-142 |
| US-121 | V1 | SYS-136 |
| US-122 | V1 | SYS-140 |
| US-123 | V1 | SYS-141, SYS-152 |
| US-124 | V1 | SYS-143 |
| US-125 | V1 | SYS-144 |
| US-126 | V1 | SYS-150 |
| US-127 | V1 | SYS-153 |
| US-128 | V1 | SYS-155 |
| US-129 | V1 | SYS-145, SYS-156, SYS-157, SYS-158, SYS-159 |
| US-130 | V1 | SYS-160 |

| US-131 | V1 | SYS-161, SYS-162, SYS-165 |
| US-132 | V1 | SYS-163, SYS-164, SYS-165 |
| US-133 | V1 | SYS-162, SYS-164, SYS-165 |
| US-134 | V2 | SYS-166 |
| US-135 | V1 | SYS-167 |

## Historical integration evidence

T-092 records the proposed harness-specific checks associated with retired US-089 and US-090. SYS-083 and T-091 cover the Aviary decision-context contract under US-088. T-092 carries no Aviary product acceptance obligation.
