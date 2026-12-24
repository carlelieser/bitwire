# ADR-0013: The job list is a view the engine holds

Status: Accepted (2026-12-23)

## Context
The job list must scale to 1,000,000 jobs, so a client holds only part of it.
`job.list` pages, `ids` reads, and `job.*` events were each correct alone, but
they share no point of consistency: no read carries a version, no event
carries a position, and `events.resync` says only that something was lost. A
client that rebuilt the order from them had to infer which read saw which
change. Five reviews found five defects where those inferences met (#131–#135).

## Decision
The engine holds each open list as a view: the ordered members of one query,
the selection, and the selected jobs that no longer match. One actor per view
subscribes to domain events before reading its snapshot, refreshes a changed
job by reading it as it is now (idempotent), and writes its replies and
versioned, positional changes (`view.changed`, `view.reset`) to the
connection in one sequence. The client renders a window of the view and
infers nothing. Bulk actions name the view's selection.

## Consequences
Positive: membership, order, the selection and lost events have one owner;
every message a client applies has a version one more than the last; a
client holds only its window; select-all and ranges cost one call.
Negative / costs: the engine holds (key + 24) bytes per member per open view,
bounded by 4 views a connection and 32 an engine; the selection does not
outlive the connection; a sort by a live value is frozen when the view opens.

## Alternatives considered
- Keep the client-side window (#131–#135): rejected, as the missing version
  cannot be inferred and every fix met the next interaction.
- Add a version to `job.list` replies and events, and keep the order in the
  client: rejected, as the client would still hold every id (100 bytes each)
  and replay positions it cannot compute for jobs outside its pages.

## References
Kubernetes API concepts, "Efficient detection of changes" (resourceVersion,
list then watch); Firestore `DocumentChange` (`oldIndex`, `newIndex`);
AG Grid Server-Side Row Model, selection state.
