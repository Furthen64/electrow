# 17. Sources and waveforms

## Current behavior

Electrow has ideal two-terminal DC voltage and current sources. The Falstad text and XML importers report non-DC voltage sources and voltage-limited current sources as unsupported.

## Work

- [ ] Implement sine, square, triangle, sawtooth and pulse voltage sources with explicit units for amplitude, frequency, bias, phase and duty cycle where applicable. Add pulse timing fields required by the supported dump variants. Keep existing DC documents valid.
- [ ] Add single-terminal rails, variable voltage, clock and battery/rail presets. Let users configure a source from its schematic symbol and adjust a variable rail while running.
- [ ] Define source evaluation at DC, reset, accepted transient steps and retries. Handle waveform discontinuities across adaptive timesteps and edits to a running source.
- [ ] Import source and rail records and flags in the supported text/XML variants. Export the same subset through [Task 15](15-circuit-files-sharing-and-import-feedback.md).
- [ ] Add sweep, AM/FM and seeded noise as subsequent slices, with reproducible reset behavior. Evaluate voltage-limited current sources separately and track audio/data inputs in [Task 24](24-audio-data-and-embedding.md).

## Acceptance checks

- [ ] Check known sine amplitude, offset and frequency, and square/pulse edge times and duty cycle at solver timestamps.
- [ ] Run an AC RC filter with analytically known attenuation and phase, and a half-wave rectifier with the existing diode. Import representative source records and verify their settings and output.
- [ ] Check that reset and rejected steps produce repeatable waveforms, including pulses near step boundaries. Confirm existing DC divider and source fixtures still pass.

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs), [Falstad element mapping](../engine/src/falstad/elements.rs) and [XML import](../engine/src/xml_import.rs). CircuitJS behavior references include `VoltageElm.java`, `RailElm.java`, `ClockElm.java`, `VarRailElm.java`, `SweepElm.java`, `AMElm.java` and `FMElm.java`.
