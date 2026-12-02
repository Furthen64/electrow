# 004. Sync baseline inconsistency on topology_edit failure

**Status:** open
**Area:** web/js/circuit.js

## Symptom
In `CircuitDocument.sync()`, if `topology_edit` fails, the baseline is set to the pre-edit snapshot and the function returns early — parameter changes for that same gesture are never re-sent, but the UI still treats the gesture as "synced" or drops it entirely, depending on the path. The engine and the UI drift until the next sync.

## Evidence
`web/js/circuit.js` (`sync`): on failure sets `this.synced = baseline` and `return result`; on success the baseline is rebuilt with element params from `previous`/`{}` and the `parameter_edit` loop runs. Failure leaves `this.synced` inconsistent with the engine's actual state.

## Suggested fix
After a failed `topology_edit`, roll back the document to the pre-edit baseline (or re-sync from the engine) and re-send pending parameter edits; do not claim params were synced when they weren't.

## Acceptance
A rejected gesture leaves UI and engine identical; a retry after the failure converges to a consistent state.
