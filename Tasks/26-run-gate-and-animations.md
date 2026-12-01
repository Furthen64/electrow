# 26. Gate Run and block electricity animations on a connected circuit

## Current behavior

Run, Pause, Step and Reset are wired up and Run uses the Python driver. The
engine already reports `status: "failed"` and open-loop diagnostics
(`no_ground`, `floating_node`, `singular_matrix`) when the circuit is
disconnected, and the renderer blanks current flow once the snapshot reports a
failed status. However the Run control is never *gated*: the user can still
press Run with a broken/open circuit, the driver keeps ticking and the
disconnect is only visible as a status message — not as an actual refusal —
and stale animations can remain visible for a tick after the circuit is
pulled apart.

## Work

- [x] Make the Run control refuse to start when the circuit is
  disconnected (open-loop diagnostics present): the button is disabled with a
  clear reason, and a guard in the handler shows the reason instead of
  silently starting the driver.
- [x] Auto-pause the driver and drop in-flight animations when a snapshot
  reports a disconnected circuit while polling is active, and keep the
  schematic clean (no stale current flow) until the user repairs or resets.
  (Animation rendering is now gated on `snapshot.status === "running"`, so
  paused and failed snapshots stop the current dots even if a stale value
  would otherwise keep them visible.)
- [x] Keep the open-loop diagnostics panel as the source of truth; do not add
  a second connectivity checker — reuse the engine's diagnostics and status.

## Acceptance checks

- [x] Pull the demo divider apart while running: polling stops, no electricity
  animations are drawn and the Run button is disabled with an explanation.
- [x] Repair the circuit (or Reset) and Run works again. (UI re-enables Run on the first healthy snapshot after repair.)
- [x] Browser checks exercise the same path (status panel flags the open loop;
  Run is disabled; pause stops the simulation and marks it not-running; stale
  animations do not draw while paused or failed).

Electrow entry points are [app.js](../web/app.js) (Run handler,
`updateSolverStatus`, snapshot renderer),
[renderer.js](../web/js/renderer.js) and [engine lib.rs](../engine/src/lib.rs)
(snapshot `status` + `diagnostics`). CircuitJS behavior references include
`SimulationManager`/`EditCore` for open-loop handling.
