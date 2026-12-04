# Frontend node-identity test failures

## Status

Reviewed on 2026-12-04. The six failures in `node tests/test_circuit.mjs` are stale expectations, not evidence of a solver regression. No behavior change was made during the review.

## Findings

The failing checks expect logical node IDs to remain unchanged after moving, rotating, mirroring, or dragging a terminal:

- `tests/test_circuit.mjs`: rotate and mirror node-ID checks (around lines 61 and 76).
- The resistor and BJT `movePost` node-ID checks (around lines 103 and 115).
- The move-and-rotate check expects a BJT to remain electrically connected to a stationary wire (around line 151).
- The plain-move check expects explicit IDs such as `nA`/`nB` to survive geometry changes (around line 178).

`CircuitDocument.commit()` reconciles terminal IDs from their snapped positions, and geometry changes remove explicit node overrides. This is consistent with the editor behavior that moving a component away from a stationary connection detaches it. The browser suite verifies detachment and that rotated terminals get IDs for their new positions.

The rotate/mirror comments in `web/js/circuit.js` currently say terminal identity and connectivity are unchanged; those comments conflict with the geometry-derived behavior and should be clarified when updating the tests.

## Follow-up

Update the tests to assert the intended geometry-derived IDs and connectivity: wires that still share a terminal position remain connected, while moving only one side away disconnects it. Keep the existing browser checks for drag-out/detach behavior. Avoid changing the editor to preserve synthetic IDs unless the project deliberately adopts a different connectivity model.
