# 17. Sources and waveforms

## Current behavior

Electrow has ideal two-terminal DC and waveform sources, single-terminal ground-referenced rails, adjustable rails, clock outputs, a swept-frequency source and AM/FM/noise sources. Current sources support an optional voltage-compliance limit.

The sweep starts at its minimum frequency and zero phase. Linear/logarithmic frequency is integrated analytically against simulation time; bidirectional mode ramps back to minimum, otherwise frequency restarts at minimum after reaching maximum. It is stateless, so reset and rejected/adaptive steps are deterministic. DC analysis uses zero volts.

AM multiplies a sine carrier by a sine envelope; FM integrates its deviation into the carrier phase analytically, so both are stateless across reset and adaptive retries. Seeded noise draws one reproducible sample per accepted step and holds it through that step; reset restarts the sequence and rejected steps do not consume samples. DC analysis applies only the configured bias. The voltage-limited current source uses a smooth tanh compliance companion with bounded Newton steps.

## Work

- [x] Implement sine, square, triangle, sawtooth and pulse voltage sources with explicit units for amplitude, frequency, bias, phase and duty cycle where applicable. Add pulse timing fields required by the supported dump variants. Keep existing DC documents valid.
- [x] Add single-terminal rails, variable voltage, clock and battery/rail presets. Let users configure a source from its schematic symbol and adjust a variable rail while running.
- [x] Define source evaluation at DC, reset, accepted transient steps and retries. Handle waveform discontinuities across adaptive timesteps and edits to a running source.
- [x] Import source and rail records and flags in the supported text/XML variants. Export the same subset through [Task 15](15-circuit-files-sharing-and-import-feedback.md).
- [x] Add the swept-frequency source as a separate slice, with reproducible reset and adaptive-step behavior.
- [x] Add AM/FM and seeded noise as subsequent slices and evaluate voltage-limited current sources. Audio/data inputs remain tracked in [Task 24](24-audio-data-and-embedding.md).

## Acceptance checks

- [x] Check known sine amplitude, offset and frequency, and square/pulse edge times and duty cycle at solver timestamps.
- [x] Run an AC RC filter with analytically known attenuation and phase, and a half-wave rectifier with the existing diode. Import representative source records and verify their settings and output.
- [x] Check that reset and rejected steps produce repeatable waveforms, including pulses near step boundaries. Confirm existing DC divider and source fixtures still pass.
- [x] Check rail DC output, live variable-rail edits, clock levels, presets and Falstad text/XML round trips.
- [x] Check linear/logarithmic and bidirectional sweep timing, DC behavior, reset/rejected-step repeatability, and Falstad text/XML mapping.
- [x] Check AM envelope/carrier and FM integrated-phase values at solver timestamps, and seeded-noise bounds, step-hold, reset and rejected-step repeatability.
- [x] Check current-source compliance saturation, plus Falstad text/XML round trips for AM, FM, noise and voltage-limited current records.

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs), [Falstad element mapping](../engine/src/falstad/elements.rs) and [XML import](../engine/src/xml_import.rs). CircuitJS behavior references include `VoltageElm.java`, `RailElm.java`, `ClockElm.java`, `VarRailElm.java`, `SweepElm.java`, `AMElm.java`, `FMElm.java`, `NoiseElm.java` and `CurrentElm.java`.
