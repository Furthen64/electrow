# 25. Solver scaling and regression coverage

## Current behavior

Electrow uses dense modified nodal analysis, LU factorization and adaptive retry. It already has numeric fixtures and a release performance harness. CircuitJS references include large resistor grids and circuits with more stateful and nonlinear components than the current Electrow suite.

## Work

- [ ] Extend numeric fixtures alongside new component families. Compare with analytic results where available and with repeatable reference traces where model semantics match. Record units, tolerances, operating regions and reset/retry expectations.
- [ ] Add generated resistor grids, large passive networks, mixed nonlinear circuits and representative topology-edit workloads to the performance harness. Measure analysis, factorization, accepted-step throughput, retries and memory before selecting a scaling change.
- [ ] Evaluate sparse assembly/factorization and reuse for stable topology or constant stamps. Preserve deterministic results, diagnostics and the dense path for small cases where measurements justify it.
- [ ] Exercise solver and transport behavior under sustained capture, many probes, repeated edits and load/reset cycles. Track changes in round-trip latency and payload size when acquisition changes.
- [ ] Keep a browser smoke circuit for each major workflow and targeted import tests for unsupported records and legacy documents. Follow existing verification instructions for releases.

## Acceptance checks

- [ ] Run release benchmarks against the clean baseline and report before/after measurements on the same workloads and machine.
- [ ] Check candidate solver paths against known answers and one another for well-conditioned cases, and verify useful singular/nonconvergence diagnostics for failing cases.
- [ ] Run the workspace, HTTP, browser and applicable benchmark checks for all implementation slices that affect these boundaries.

Electrow entry points are [solver.rs](../engine/src/solver.rs), [numeric fixtures](../engine/tests/validation.rs), [performance harness](../engine/examples/perf_bench.rs) and [transport benchmark](../tests/boundary_bench.py). CircuitJS behavior references include `SimulationManager.java` and the resistor-grid examples in the local `public/circuits/` catalog. See the existing [performance notes](../Docs/performance.md).
