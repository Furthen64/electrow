# 009. Concurrent save file collisions

**Status:** open
**Area:** backend/server.py

## Symptom
Concurrent saves to the same file name can interleave: `export_circuit` → write tmp → `replace()` has no shared lock, so two concurrent saves can produce torn content relative to each other (last-wins, but not in a defined order).

## Evidence
`backend/server.py` (`/api/circuit/save`, `_call_engine("export_circuit")` + `temporary.write_text` + `replace`): no per-name lock.

## Suggested fix
Serialize saves per circuit name (or a single global save lock) around the export and the tmp write.

## Acceptance
Concurrent saves to the same name produce a valid, consistent file whose contents match one of the two edits.
