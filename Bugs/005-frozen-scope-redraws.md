# 005. Frozen scope still redraws and re-queries on every acquisition page

**Status:** open
**Area:** web/js/scope.js

## Symptom
`Scope.addAcquisition` iterates all samples and calls `draw()` even when the scope is frozen, wasting per-poll work (50 ms) and re-running cursor handling against stale data.

## Evidence
`web/js/scope.js` (`addAcquisition`, `draw`): no frozen check around the acquire/draw path.

## Suggested fix
Early-return when `frozen` (still record samples only if the frozen frame is meant to be updated, otherwise nothing).

## Acceptance
Frozen scope renders once per acquire-free interval; CPU idle while frozen.
