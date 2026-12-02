# 004. Sync baseline inconsistency on topology_edit failure

**Status:** fixed
**Area:** web/js/circuit.js

## Symptom
In `CircuitDocument.sync()`, if `topology_edit` fails, the baseline is set to the pre-edit snapshot and the function returns early — parameter changes for that same gesture are never re-sent, but the UI still treats the gesture as "synced" or drops it entirely, depending on the path. The engine and the UI drift until the next sync.

## Evidence
`web/js/circuit.js` (`sync`): on failure sets `this.synced = baseline` and `return result`; on success the baseline is rebuilt with element params from `previous`/`{}` and the `parameter_edit` loop runs. Failure leaves `this.synced` inconsistent with the engine's actual state.

## Resolution
The baseline contract is now: only edits the engine actually accepted are claimed.
- On a failed `topology_edit` the document stays as-is (callers with a gesture token revert via `revertCommit`) and `synced` is restored to the pre-gesture baseline — the engine did nothing, so nothing is claimed.
- On a failed `parameter_edit`, only the parameter edits that landed before the failure are recorded (`per-element` succeededParams tracking); the rest keep their old params in the synced baseline. Previously the whole baseline was restored to old params, which mis-claimed edits that had landed.
- Verified via node repro: a failure on element 2 leaves element 1's changed params claimed and element 2 at old values. 56/56 browser checks pass.

## Suggested fix (was)
After a failed `topology_edit`, roll back the document to the pre-edit baseline (or re-sync from the engine) and re-send pending parameter edits; do not claim params were synced when they weren't.

## Acceptance
A rejected gesture leaves UI and engine identical; a retry after the failure converges to a consistent state.
