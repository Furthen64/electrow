# 16. Simulation controls and DC operating point

## Current behavior

Run, Pause, Step and Reset are wired up. Manual Step accepts a timestep and count. Run uses a Python driver with a 16 ms tick, four steps per tick and a fixed requested timestep. The engine reports its actual timestep and already adapts within internal bounds. Imported circuit options include min/max timestep, adaptive mode, voltage range and auto-DC-on-reset, but loading a document creates a solver with default settings. There is no DC operating-point command.

## Work

- [x] Add a simulation settings control with separate simulated-time and playback settings. Wire validated min/max timestep and an explicit adaptive policy into the engine. Define compatibility for old documents and preserve manual Step.
- [x] Add a Run speed control and distinguish driver cadence, simulated duration advanced and display polling. Surface convergence failures and allow recovery from a paused state.
- [x] Add an explicit DC operating-point command. Define reactive-element behavior, time-varying source bias, nonlinear initial guesses, and how the result can initialize a subsequent transient run. Make automatic operating-point initialization on Reset an opt-in document setting.
- [x] Persist applied settings and show effective timestep, warnings and failure state. Hand off voltage color range and other presentation preferences to [Task 22](22-instruments-annotations-and-presentation.md).

## Acceptance checks

- [x] Load a circuit with non-default timestep bounds. Verify both manual Step and Run use the settings and that changing playback speed leaves simulated-time behavior consistent. (Engine settings are wired into the solver; Python driver speed only changes steps-per-tick. Browser checks not re-run.)
- [x] Check a DC divider, a reactive circuit with a known steady state and a nonlinear bias circuit. Exercise singular or nonconvergent cases and verify recovery. (Engine-level: divider, RC/RL steady states, singular and nonlinear-convergence unit tests; browser-level not re-run.)
- [x] Save and reopen settings, test invalid bounds, and confirm legacy inputs still load. (API tests cover settings round-trip, invalid bounds and legacy documents.)

Electrow entry points are [circuit options](../engine/src/circuit_doc/types.rs), [engine commands](../engine/src/lib.rs), [solver.rs](../engine/src/solver.rs), [Python driver](../backend/engine_client.py) and [app.js](../web/app.js). CircuitJS behavior references include `EditOptions.java`, `CommandManager.java` and `SimulationManager.java`.
