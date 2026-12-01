# 22. Instruments, annotations and presentation

## Current behavior

The schematic already animates element current and the browser has measurement, node and diagnostics panels. The engine's wire current reading is a constant zero. The model registry has no probes, meters, labels or stop triggers.

Task 14.3 provides snapshot subscriptions for `node_voltage` and `differential_voltage` using `node_id` and optional `reference_node_id`, plus signed element `power`; unavailable node readings carry `available: false`. Probe and node readout UI can subscribe to these quantities directly.

## Work

- [ ] Add voltage probes, test points and a node readout with a direct way to send a reading to the scope. Define passive display probes separately from instruments that stamp the circuit. Add voltmeter, ammeter and wattmeter behavior with documented loading and sign. Follow with an ohmmeter that has explicit excitation behavior.
- [ ] Add text, lines and boxes as schematic annotations. Add labeled nodes with a clear distinction between a visible note and an electrical connection. Preserve annotations and connectivity through file and clipboard operations.
- [ ] Add toggles for voltage coloring, current dots and direction convention, values, power coloring, grid size, cursor crosshair and light/print presentation. Use engine measurements and applicable stored circuit options. If showing current on ideal wires, derive an engine result for supported cases and display ambiguity for loops.
- [ ] Make diagnostics highlight the corresponding elements or nodes where possible. Add a simulation stop trigger as a separate engine feature driven by accepted-step data.
- [ ] Follow with decimal displays, lamps, LED arrays, and DC and three-phase motor models. Keep each model's loading and state explicit.

## Acceptance checks

- [ ] Apply a high-impedance probe to a divider and verify the expected midpoint. Compare ammeter and wattmeter readings against a known load.
- [ ] Verify two matching net labels connect electrically and a text label has no electrical effect. Check save/reopen and copy/paste after [Task 13](13-schematic-editing-and-geometry.md).
- [ ] Toggle display settings and confirm the underlying readings stay consistent. Test a stop trigger between browser polls once [Task 14](14-scope-channels-and-acquisition.md) lands.

Electrow entry points are [renderer.js](../web/js/renderer.js), [app.js](../web/app.js) and [solver measurements](../engine/src/solver.rs). CircuitJS behavior references include `Menus.java`, `ProbeElm.java`, `AmmeterElm.java`, `WattmeterElm.java`, `LabeledNodeElm.java`, `TextElm.java` and `StopTriggerElm.java`.
