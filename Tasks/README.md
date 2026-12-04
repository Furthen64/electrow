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
| [15. Circuit files, sharing and import feedback](15-circuit-files-sharing-and-import-feedback.md) | Save/Save As, local draft recovery, drag/drop import, and Falstad text export with skip notes are done. Shareable links and PNG/print export are not done yet | Keep 13/17 geometry and source coverage in mind; remaining work: shareable links and PNG export |
| [16. Simulation controls and DC operating point](16-simulation-controls-and-dc-operating-point.md) | Complete — engine min/max dt + adaptive policy, DC solve command, auto-DC-on-reset opt-in, settings persistence and snapshot exposure, Python run-speed control, UI panel | Done |
| [17. Sources and waveforms](17-sources-and-waveforms.md) | Sine/square/triangle/sawtooth/pulse sources implemented with explicit params, DC-bias-only DC analysis, reset/retry semantics, and text/XML import; rails, clock and variable-rail presets and sweep/AM/FM deferred | Next: rails/clock slices, then 14.4/14.5 acceptance |
| [18. Passive components, switches and magnetics](18-passive-components-switches-and-magnetics.md) | Core RLC and SPST exist. Interactive and coupled devices are missing | Start with SPST, potentiometers and initial conditions. Use 17 for AC validation |
| [19. Semiconductor models](19-semiconductor-models.md) | LED/Zener support, MOSFET body-diode/bulk support, generic NMOS presets, a Diotec 2N7000 catalog record, and legacy forward-drop import are complete; BJT regions and custom model records remain | Use 12 for properties and 17 for rectifier and switching fixtures |
| [20. Analog building blocks](20-analog-building-blocks.md) | Controlled sources, op-amps and analog ICs are missing | Start with controlled sources. Use 17 for time-domain examples |
| [21. Logic and mixed-signal components](21-logic-and-mixed-signal-components.md) | Digital components and their interaction with analog networks are missing | Use clocks from 17 and comparator or controlled-source work from 20 where applicable |
| [22. Instruments, annotations and presentation](22-instruments-annotations-and-presentation.md) | The web UI displays readings and diagnostics, with few schematic instruments or display controls | Use 13 for geometry and 14 for measurement targets |
| [23. Subcircuits, examples and import coverage](23-subcircuits-examples-and-import-coverage.md) | One built-in demo and a narrow import subset. Reusable blocks and a circuit library are missing | Start the example library early. Expand as 13–22 land |
| [24. Audio, data and embedding](24-audio-data-and-embedding.md) | No capture/playback, sampled inputs or embedding API | Use 14 for acquisition and 17 for input timing |
| [25. Solver scaling and regression coverage](25-solver-scaling-and-regression-coverage.md) | Larger circuits hit dense-solver costs. New component families need numerical coverage | Extend fixtures and benchmarks alongside model work. Measure before selecting optimizations |
| [26. Run gate and animations](26-run-gate-and-animations.md) | Complete — Run refuses to start with an open loop, auto-pause and animations stop | Gate Run on open-loop diagnostics and stop animations on failure |

## Implementation boundaries

- Keep the reference checkouts read-only and follow the existing [provenance policy](../PROVENANCE.md). The reference class names in each task are starting points for checking behavior and dump formats. In the Vactrol and LVLabs checkouts, the Java classes are under `src/com/lushprojects/circuitjs1/client/`.
- Keep simulation state, component physics, and authoritative measurements in Rust. Python owns the worker and HTTP/file workflows. The browser renders results and sends user edits.
- Track what works at the engine, import, and browser levels. A new device should have a numeric fixture and a normal placement/edit workflow. For features intended to load CircuitJS circuits, exercise real-format records and report unimplemented variants explicitly.
- Keep existing Electrow documents loadable when adding fields. Check save/reload and reopening imported circuits whenever the work touches persistence. Use the repository verification commands for implementation work. [Agent instructions](../AGENTS.md)
