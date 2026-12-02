# 007. Transport revision/epoch ordering races

**Status:** open
**Area:** web/js/transport.js

## Symptom
`revision` is updated before the snapshot-staleness check; `refreshNow()` pulls acquisition pages after every command while a throwing `onAcquisition`/`onSnapshot` listener would break ordering silently. Listener exceptions propagate into the request queue and can stall subsequent commands.

## Evidence
`web/js/transport.js` (`sendNow`, `refreshNow`, listener loops): no try/catch around `listener(...)` calls; `revision`/`sequence` updated before the `result.sequence <= this.sequence` guard.

## Suggested fix
Wrap listener invocations in try/catch (or queue them), and update `sequence`/`revision` only after the staleness check.

## Acceptance
A throwing listener does not stall the request queue; stale snapshots are discarded consistently.
