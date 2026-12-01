# 14. Scope channels and acquisition

## Current behavior

The engine supplies element voltage and current subscriptions and snapshot node voltages. The schematic subscribes automatically to up to 60 readings and registers those IDs with a single browser scope. The Measurements form separately subscribes under the ID `signal`, which is displayed in the measurements table but never registered as a scope trace. The canvas uses a fixed 10 ms time window, a shared Y scale and one point per received snapshot. Scopes have no add/remove channel API, no pause or cursor, no CSV export, no trigger and no statistics. Samples taken between the Python driver's 16 ms ticks and the browser's 50 ms snapshot polls are discarded, so a pulse shorter than the polling interval cannot be captured.

## Sub-tasks

### 14.1 Channel management on existing snapshots

Make the existing subscription readings usable as scope channels without changing the engine protocol.

Work:

- [x] Add explicit channel operations to `Scope`: add, remove and replace channels by stable ID, with stable colors and units. Removing one channel must not renumber or lose the others.
- [x] Register the Measurements form's `signal` subscription as a scope trace without dropping the schematic's automatic readouts. Add a trace from a selected element using the existing properties/selection workflow.
- [x] Clear or rebind traces when their targets disappear, or when the circuit is reset, replaced or loaded. Fix the empty-document path that currently leaves stale subscriptions and traces behind.
- [x] Keep channel state consistent when a topology edit removes a subscribed element (the engine currently leaves those subscriptions reading zero).
- [x] Add browser checks for adding and removing one channel and for reset/new-circuit behavior.

Acceptance checks:

- [x] Plot a divider voltage and a resistor current by selecting them on the schematic. Add the Measurements-form signal, remove one channel, and confirm the other trace, the circuit readouts and the measurements table still work. Reset or replace the circuit and confirm no stale traces remain.

### 14.2 Scope presentation and controls

Give each channel usable display controls once channel identity is stable. Multiple scopes, stack/combine/separate modes and undocked views stay deferred until channel management is settled.

Work:

- [x] Independent time window and amplitude controls, with explicit voltage and current axes for readings that use different units.
- [x] Pause/freeze, cursor readout, and CSV export with the channel's units in the output.
- [x] Keep legend entries, colors and units tied to the channel ID rather than the subscription order.
- [x] Add browser checks for freeze, cursor, CSV contents and independent time/amplitude settings.

Acceptance checks:

- [x] Freeze a running trace, read a value at a cursor, export CSV with correct units, and change one channel's time or amplitude without disturbing the other channels.

### 14.3 Measurement quantities and unavailable values

Extend what can be subscribed to and make missing readings explicit.

Work:

- [ ] Expose node-to-ground and differential voltage, then add signed power and terminal-specific readings where the engine can define them.
- [ ] Use stable channel identities across edits and replace snapshot's `unwrap_or(0.0)` fallback with an explicit unavailable value.
- [ ] Extend `Docs/interface-schema.json` and the protocol version as needed for new quantities, units and result fields; add API tests for each new reading.
- [ ] Coordinate with Task 22 so probes and node readouts can target these channels directly.

Acceptance checks:

- [ ] Subscribe to a node-to-ground voltage, a differential voltage and signed power; verify the values against the circuit and confirm an unavailable reading is reported explicitly rather than as zero.

### 14.4 Bounded acquisition stream

Capture accepted solver steps so the scope sees samples that the browser polling interval misses. This is the protocol/backend critical path and follows the simulation-control work in Task 16.

Work:

- [ ] Add a bounded, timestamped sample buffer filled from accepted steps, with min/max envelopes and explicit gap markers.
- [ ] Define a new acquisition command or stream through the Rust engine, Python client, HTTP layer and browser transport; respect the single-in-flight request rule and the request/response size caps. Decide whether the stream is replaceable or append-only and document it.
- [ ] Define reset, topology-edit and new-circuit behavior for the buffer and for stale subscriptions.
- [ ] Consume the stream without disturbing snapshot-driven panels; measure round-trip size with `tests/boundary_bench.py`.

Acceptance checks:

- [ ] With Task 17, capture a pulse shorter than the browser polling interval. Run past the buffer capacity, then reset or replace the circuit; verify bounded history, clean traces and the measured worker payload size.

### 14.5 Analysis, triggers and advanced plots

Use the acquired samples for measurements and plots that need a known time base and gap information.

Work:

- [ ] Add rising/falling edge trigger, peak-to-peak, mean, RMS, frequency and duty cycle on acquired channels.
- [ ] Add X-Y plots and FFT only after simultaneous channels, uniform sampling or explicit resampling, and gap reporting are verified.
- [ ] Share the cursor and CSV output with Task 14.2 so exported units and readout positions agree.

Acceptance checks:

- [ ] With Task 17, acquire a sine with known frequency and RMS and a short pulse. Verify the capture, time axis, trigger position, statistics and CSV units; report gaps rather than interpolating over them.

## Order and dependencies

- 14.1 → 14.2: browser-only, and 14.1 can start immediately.
- 14.3 and 14.4 both touch the engine and `Docs/interface-schema.json`; sequence them or agree on one protocol/version change before working in parallel.
- Task 16 precedes 14.4 for cadence control. Task 17 is needed for the 14.4/14.5 waveform checks. Task 22 consumes 14.3/14.4 for probes and stop triggers. Task 24 builds on 14.4 for recorded output.

Electrow entry points are [scope.js](../web/js/scope.js), [app.js](../web/app.js), [editor.js](../web/js/editor.js), [transport.js](../web/js/transport.js), [engine_client.py](../backend/engine_client.py), [engine snapshots](../engine/src/lib.rs) and [interface-schema.json](../Docs/interface-schema.json). CircuitJS behavior references include `Scope.java`, `ScopePropertiesDialog.java`, `ScopePopupMenu.java`, `ScopeTrigger.java` and `ScopeFFT.java`.
