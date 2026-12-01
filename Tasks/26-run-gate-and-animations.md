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

## Findings (2026-12-01)

Engine + browser validation of the remaining gap. The existing check fails
for the exact scenario the user reports ("break the circuit while running"):

- Deleting the divider wire while running leaves the engine at `running` /
  `status: "running"` with empty diagnostics. The chain source → upper R →
  lower R → dead end still solves: the voltage source fixes the top node, the
  resistors propagate that voltage into the dead end. Currents on the
  upper/lower resistors remain non-zero (e.g. `n220_100=10 V`, `n420_100=5 V`),
  so animations keep drawing — Run is never refused.
- Moving the resistor away (new endpoint positions → new node ids) does fail:
  floating nodes + `singular_matrix` make the snapshot `status: "failed"`,
  `running: true`. The UI gate then works, but the driver keeps calling `step`
  in the background.
- Browser harness check (run then delete wire, wait 1.5 s, read snapshot):
  observed `status: "running"`, `running: true`, `btn-run` enabled — this
  is the reproduced bug.

Root cause: the trace of `status: "failed"` on broken circuits only comes
from a singular matrix / non-convergence. A solvable-but-open circuit
(dead-end leg on a live source) is not reported as disconnected at all, so no
auto-pause or gate can trigger; animations keep the last valid currents.

Covered by this slice but not yet fixed: a "broken" circuit needs an
engine-side open-loop verdict independent of matrix singularity — e.g. every
active node must be part of a closed loop reachable from a voltage/current
source and a ground reference. Until the engine reports the open-loop state,
Run must stay blocked and the animations must stay off even for solvable-but
broken circuits.

## Resolution (2026-12-01)

The verdict now lives in the engine. `Circuit::refresh_diagnostics` checks
that every non-wire element lies on a closed path, that a driving source and a
ground reference exist, and that all nodes are reachable; it emits
`no_source`, `open_path` and a summary `open_loop` diagnostic alongside the
existing ones. `Circuit::closed_loop()` is exposed as `closed_loop` in every
snapshot. `status` is `failed` whenever that verdict is false (without waiting
for a singular matrix), and `run`, `step` and `dc` refuse with error code
`open_loop`. Topology edits immediately refresh status and stop `running`, so
moving a component away blocks the UI on the very next snapshot. Snapshot
measurements are marked unavailable while the verdict is false, and the
renderer gates current dots on both `status === "running"` and
`closed_loop !== false`. The Python driver stops on the refused `step`, so a
break while running also pauses the worker.

Note: deleting the demo wire is not actually an open loop — `analyze()` has
already merged its endpoints through the source/ground node, so the loop
remains closed. The browser check now moves the lower resistor off its node
instead, and verifies that reconnecting it re-enables Run.
