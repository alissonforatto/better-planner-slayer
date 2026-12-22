# Google Calendar meeting import proposal

The planner currently stores only a meeting name and duration. This proposal keeps those fields compatible with the web app. No account is connected yet.

## Daily flow

1. In Configurações, choose **Conectar Google Agenda**. Explain that imported names can appear in Slack and AI drafts before asking for access.
2. When a day opens, fetch its meetings in the background. Show **Reuniões · 3 sugestões · 1h30** with a review action. Keep manual entry available offline.
3. Preview each suggestion with a checkbox, local time, editable name and minutes. Default private events to **Reunião privada**. Offer **Usar nomes genéricos** for all events.
4. Apply the selected suggestions in a single undoable edit. Recompute **Total do dia** immediately. Only confirmed names and durations enter the plan.
5. Offer automatic insertion for new days as a separate opt-in after the first preview. Never silently change an existing plan.

## Event selection

Use the [Calendar events list](https://developers.google.com/workspace/calendar/api/v3/reference/events/list) on the primary calendar. Request the [read-only scope for owned calendars](https://developers.google.com/workspace/calendar/api/auth) and use desktop OAuth with a system browser and OS keyring. Keep credentials outside the plans directory.

- Query from local midnight to the following midnight in the planner's time zone. Expand recurring occurrences, follow all pages and use the actual elapsed minutes inside the selected day.
- Skip cancelled, declined, all-day, free, focus-time, out-of-office and working-location events. Leave tentative invitations unchecked. Flag overlaps and show the time counted twice before applying.
- Never copy descriptions, conference links, attendee lists or calendar identifiers into Slack, prompts or plan exports.

## Reconciliation

Keep calendar occurrence identifiers and last imported values in a separate local record keyed by account and date. On first import, offer to match an existing Daily by normalized name and duration, including the default 30-minute row. Ask about ambiguous matches. Repeating an unchanged import must add zero rows.

After a reschedule, cancellation or local edit, show the difference before applying changes. Never delete a manual meeting. If the date changes during a request, discard stale results. On failure, keep the current plan and show a retry action. Disconnecting removes tokens and import metadata and keeps confirmed plan entries.

## Acceptance checks

Test recurring exceptions, overlapping meetings, midnight boundaries, private events, duplicate Daily rows, offline startup, revoked access, repeated refresh, undo and a day switch during a slow fetch. Verify with a test Workspace account before enabling automatic import.
