# Priority filter implementation plan (SYS-115 / T-124)

The V2 operator filter makes lower-priority pending work inspectable without
changing stored priorities or queue positions. The provisional terminal control
is `F`, then `0`–`5` for the maximum or `a` for all; `Esc` cancels. The existing decision queue orders by
an effective importance of 0–5: explicit override, then associated project
priority, then submitted importance. A filter must use that same resolved value
and must not mutate the underlying records, positions, versions or retry keys.

The current primary view groups matching decision content across requesters and
uses its highest-priority pending member as the representative. Filtering only
that representative would hide an eligible lower-priority member whenever an
identical higher-priority member exists. Apply the threshold to pending members
before selecting a filtered representative, while retaining the complete
membership in the group inspection view. Identify the displayed representative
and show that a filter is active, so actions still target a specific original
request; grouping must never answer another member. Clearing the filter must
restore the ordinary unfiltered representative and order.

A paged filter needs to operate before the service applies its response offset;
filtering each client page independently could miss matches beyond that page.
The provisional service read uses a distinct grouped queue operation with a maximum importance in 0–5.
An older service cannot mistake it for an unfiltered request; the terminal must
report an unsupported or unavailable operation rather than present unfiltered
results as filtered. Document service-before-client upgrade order and retain
the current operation unchanged for older clients.

Changing or clearing the filter should reset pagination and cancel or reject
stale page responses, preserve unsent drafts and their original targets, and
retain existing help and selection safety. The filter is a view state, not a
persistent priority override. Pages remain separate snapshots: concurrent
answers, priority changes and project updates can shift them. It must not be
presented as a consistent snapshot or as security isolation.

Remaining verification should cover empty and paged terminal results,
effective project and explicit-override priorities, duplicates spanning the
threshold, changing and clearing the filter, stale in-flight results, retained
drafts, and unchanged stored positions and priorities. Exercise the normal
terminal workflow and an older service as well as service-level reads. T-124
and representative operator acceptance remain open until those checks run.
