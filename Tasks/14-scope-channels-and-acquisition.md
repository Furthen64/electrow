# 14. Scope channels and acquisition

## Current behavior

The engine supplies element voltage and current subscriptions and snapshot node voltages. The schematic subscribes automatically to up to 60 readings and registers those IDs with a single browser scope. The Measurements form separately subscribes under the ID `signal`, which is displayed in the measurements table but never registered as a scope trace. The canvas uses a fixed 10 ms time window, a shared Y scale and one point per received snapshot.

## Work

- [ ] Make existing signals useful immediately. Add a trace from a selected element or the Measurements form, remove it without dropping schematic readouts, and clear or rebind traces when their targets disappear or a circuit is reset or replaced.
- [ ] Support multiple scopes, independent time and amplitude controls, voltage and current axes, legends, pause/freeze, cursor readout and CSV export. Add stack/combine/separate and undocked views after channel management is stable.
- [ ] Expose node-to-ground and differential voltage, then add signed power and terminal-specific readings where the engine can define them. Use stable channel identities and explicit unavailable values.
- [ ] Add bounded acquisition keyed to simulation time. Deliver intermediate samples or min/max envelopes from accepted steps with cursor/gap handling. Define reset and topology-edit behavior and measure payload size through the worker.
- [ ] Use the acquisition stream for rising/falling edge trigger, peak-to-peak, mean, RMS, frequency and duty cycle. Add X-Y plots and FFT after verifying simultaneous channels, uniform sampling or explicit resampling, and reporting of gaps.

## Acceptance checks

- [ ] Plot a divider voltage and resistor current by selecting them on the schematic. Remove one channel and confirm the other channel and circuit readouts still work.
- [ ] With [Task 17](17-sources-and-waveforms.md), acquire a pulse shorter than the browser polling interval and a sine with known frequency and RMS. Verify the capture, time axis, trigger position and CSV units.
- [ ] Run past the buffer capacity and then reset or replace the circuit. Check bounded history and clean trace behavior.

Electrow entry points are [scope.js](../web/js/scope.js), [app.js](../web/app.js), [editor.js](../web/js/editor.js) and [engine snapshots](../engine/src/lib.rs). CircuitJS behavior references include `Scope.java`, `ScopePropertiesDialog.java`, `ScopePopupMenu.java`, `ScopeTrigger.java` and `ScopeFFT.java`.
