# 008. Python driver thread outlives a dead engine

**Status:** open
**Area:** backend/engine_client.py

## Symptom
If the engine exits, `_spawn` creates a new process and reader thread but the old `_responses` queue is discarded and the old reader thread may still be parked on the old stdout. The driver loop keeps issuing `step` against a dead process; the UI (`btn-run`) stays in the running state even though the backend has given up.

## Evidence
`backend/engine_client.py` (`_spawn`, `_driver_loop`, `command`): no reconciliation of the UI running flag on engine death; `stop()` reuses `_command_locked("shutdown")` which re-spawns an engine in the dead-process case (it is guarded by `poll() is None`, but that guard exists only at the call site).

## Suggested fix
On `_spawn` after a dead engine, terminate the old reader thread and reset `running`; surface the dead-engine state to the HTTP layer so the UI can un-run and refresh.

## Acceptance
Kill the engine mid-run; the UI status reflects it without a stale "running" badge, and the next command restarts cleanly.
