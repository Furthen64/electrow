# Electrow CircuitJS follow-up tasks

This backlog starts from checkpoint `2216907`. It uses the checked-out CircuitJS forks as behavior references and continues the previous task numbering. Tasks 01–13 are complete; the remaining tasks below are open. Dependencies below identify which earlier slices are useful and where they are required for end-to-end verification.

# Electrow implementation tasks

Goal: preserve the interactive Falstad experience while moving circuit simulation into Rust, hosting a local web UI through Python, and keeping browser JavaScript simple.

## Execution order

First list of tasks (now completed)

| Task | Scope | Depends on |
|---|---|---|
| [01](01-reference-analysis.md) | Compare reference source snapshots | — |
| [02](02-architecture.md) | Define boundaries and contracts | 01 |
| [03](03-rust-solver.md) | Port numerical simulation core | 02 |
| [04](04-component-models.md) | Port component models | 03 |
| [05](05-circuit-format.md) | Circuit data and Falstad import/export | 02, 04 |
| [06](06-python-backend.md) | Local server and Rust integration | 02, 03, 05 |
| [07](07-web-ui.md) | Interactive browser schematic | 05, 06 |
| [08](08-validation.md) | Numerical and integration verification | Start with 03; continue throughout |
| [09](09-performance.md) | Profile and optimize | 08 |
| [10](10-fork-features.md) | Select and integrate additional features | 04, 07, 08 |
| [11](11-release.md) | Packaging and release readiness | 06–10 |


Current list of tasks:

| Task | Current gap | Suggested order |
| --- | --- | --- |
| [12. Component palette and properties](12-component-palette-and-properties.md) | Complete — model metadata, palette, properties editor and switch toggle | Done |
| [13. Schematic editing and geometry](13-schematic-editing-and-geometry.md) | Complete — geometry preservation, selection/clipboard, post operations, wires/junctions, view and keyboard path | Done |
| [14. Scope channels and acquisition](14-scope-channels-and-acquisition.md) | 14.1–14.4 and 14.5 complete. 14.4 acceptance verifies bounded history, gap reporting and reset; 14.5 verifies sine/pulse capture, trigger position, statistics and CSV units. X-Y/FFT deferred pending verified resampling | Done |
| [15. Circuit files, sharing and import feedback](15-circuit-files-sharing-and-import-feedback.md) | Complete — file workflows, bounded local links (including CircuitJS `?ctz=` compatibility with decode limits and import report), PNG export and print layout | Done |
| [16. Simulation controls and DC operating point](16-simulation-controls-and-dc-operating-point.md) | Complete — engine min/max dt + adaptive policy, DC solve command, auto-DC-on-reset opt-in, settings persistence and snapshot exposure, Python run-speed control, UI panel | Done |
| [17. Sources and waveforms](17-sources-and-waveforms.md) | Complete — waveform/rail/clock/sweep sources plus AM/FM, seeded noise and voltage-limited current sources with reset/retry semantics and text/XML round trips | Done |
| [18. Passive components, switches and magnetics](18-passive-components-switches-and-magnetics.md) | Complete — capacitor/inductor options, potentiometer, switches, coupled magnetics, transmission lines, relays, placement and import fixtures | Done |
| [19. Semiconductor models](19-semiconductor-models.md) | Core models and supported import/export are implemented; Falstad text custom MOSFET models and nested Darlington import remain explicitly unsupported | Done for supported scope; revisit deferred formats when reference evidence supports them |
| [20. Analog building blocks](20-analog-building-blocks.md) | Three-pin differential-pair OTA, Norton current-input amplifier and 555 timer, rising-edge monostable with retriggerable pulse timing, three-pin and supply-aware five-pin op-amps, CCII+/CCII− current conveyor with type 179/CC2 import-export, delayed buffer, phototransistor optocoupler, controlled sources, push-pull/open-output comparator, Schmitt trigger, analog SPST/SPDT switches, differential and single-ended 2:1 plus 4:1, 8:1, 16:1, 32:1 and 64:1 muxes have solver/browser coverage; controlled-source text/XML import/export covers affine one-to-eight-input VCVS/VCCS and linked CCVS/CCCS expressions; CircuitJS 165/XML Timer import/export preserves 555 geometry and optional pins; three-pin CircuitJS `a`/XML `OpAmp` import/export maps gain and limits; CircuitJS 409/XML `OpAmpReal` model types 0–2 import to the powered model with approximation warnings and an editable output-current clamp; CircuitJS 407/XML optocoupler import maps to the phototransistor model; type 159/160 and XML `as`/`as2` switches and type 432/XML `AnalogMux` import/export with geometry/settings for one through six select bits; type 194/XML Monostable and type 161/XML PhaseComp import/export preserve timing/logic options and geometry; type 158/XML VCO imports preserve six-pin geometry and drive an external timing capacitor; OTA/Norton composite limitations and nonlinear/time-dependent controlled-source expressions remain open | Extend reference import and remaining analog blocks |
| [21. Logic and mixed-signal components](21-logic-and-mixed-signal-components.md) | Digital components and their interaction with analog networks are missing | Use clocks from 17 and comparator or controlled-source work from 20 where applicable |
| [22. Instruments, annotations and presentation](22-instruments-annotations-and-presentation.md) | Probe-to-scope, local display preferences and diagnostic focus implemented; meters, persistent test points, annotations, stop triggers and component models remain | Use 13 for geometry and 14 for measurement targets |
| [23. Subcircuits, examples and import coverage](23-subcircuits-examples-and-import-coverage.md) | One built-in demo and a narrow import subset. Reusable blocks and a circuit library are missing | Start the example library early. Expand as 13–22 land |
| [24. Audio, data and embedding](24-audio-data-and-embedding.md) | No capture/playback, sampled inputs or embedding API | Use 14 for acquisition and 17 for input timing |
| [25. Solver scaling and regression coverage](25-solver-scaling-and-regression-coverage.md) | Larger circuits hit dense-solver costs. New component families need numerical coverage | Extend fixtures and benchmarks alongside model work. Measure before selecting optimizations |
| [26. Run gate and animations](26-run-gate-and-animations.md) | Complete — Run refuses to start with an open loop, auto-pause and animations stop | Gate Run on open-loop diagnostics and stop animations on failure |
| [27. Component pin alignment](27-component-pin-alignment.md) | All 85 entries align on new placement. Existing layouts use saved geometry | Use Task 13 geometry and wiring workflows to verify fixes |

## Implementation boundaries

- Keep the reference checkouts read-only and follow the existing [provenance policy](../PROVENANCE.md). The reference class names in each task are starting points for checking behavior and dump formats. In the Vactrol and LVLabs checkouts, the Java classes are under `src/com/lushprojects/circuitjs1/client/`.
- Keep simulation state, component physics, and authoritative measurements in Rust. Python owns the worker and HTTP/file workflows. The browser renders results and sends user edits.
- Track what works at the engine, import, and browser levels. A new device should have a numeric fixture and a normal placement/edit workflow. For features intended to load CircuitJS circuits, exercise real-format records and report unimplemented variants explicitly.
- Keep existing Electrow documents loadable when adding fields. Check save/reload and reopening imported circuits whenever the work touches persistence. Use the repository verification commands for implementation work. [Agent instructions](../AGENTS.md)
