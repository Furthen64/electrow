# 22. Instruments, annotations and presentation

## Current behavior

The schematic animates element current and has persistent display preferences for values, grid visibility/spacing, current direction, voltage coloring, engine-measured power coloring, crosshair cursor and print presentation. Diagnostics with element or node references can focus and highlight their target. A passive Probe tool subscribes a selected node voltage to the scope; node rows also have a Scope action. The probe does not add a circuit element or load the node. The engine's wire current reading is a constant zero. Test-point persistence across circuit reloads, annotation tools, electrical net labels, dedicated voltmeter/ammeter/wattmeter and ohmmeter behavior, stop triggers and the listed component models remain unimplemented.

Task 14.3 provides snapshot subscriptions for `node_voltage` and `differential_voltage` using `node_id` and optional `reference_node_id`, plus signed element `power`; unavailable node readings carry `available: false`. Probe and node readout UI can subscribe to these quantities directly.

## Work

- [x] Add a passive node-voltage Probe tool that targets component terminals or wire segments, marks the selected node, and sends its engine reading to the scope without changing the circuit. Keep probe channels synchronized with topology edits and removals.
- [ ] Add persistent test points and a node readout with a direct way to send a reading to the scope. Add voltmeter, ammeter and wattmeter behavior with documented loading and sign. Follow with an ohmmeter that has explicit excitation behavior.
- [ ] Add text, lines and boxes as schematic annotations. Add labeled nodes with a clear distinction between a visible note and an electrical connection. Preserve annotations and connectivity through file and clipboard operations.
- [x] Add display controls for voltage coloring, current dots and direction, values, power coloring, grid visibility/spacing, cursor crosshair and print presentation. Preferences persist locally. Power coloring uses subscribed engine power readings. Ideal-wire current is not displayed because the engine does not yet provide an unambiguous reading.
- [x] Make diagnostics with element or node identifiers focus and highlight the corresponding schematic targets.
- [ ] Add a simulation stop trigger as a separate engine feature driven by accepted-step data.
- [ ] Follow with decimal displays, lamps, LED arrays, and DC and three-phase motor models. Keep each model's loading and state explicit.

## Acceptance checks

- [ ] Apply a high-impedance probe to a divider and verify the expected midpoint. Compare ammeter and wattmeter readings against a known load.
- [ ] Verify two matching net labels connect electrically and a text label has no electrical effect. Check save/reopen and copy/paste after [Task 13](13-schematic-editing-and-geometry.md).
- [ ] Toggle display settings and confirm the underlying readings stay consistent. Test a stop trigger between browser polls once [Task 14](14-scope-channels-and-acquisition.md) lands.

Electrow entry points are [renderer.js](../web/js/renderer.js), [app.js](../web/app.js) and [solver measurements](../engine/src/solver.rs). CircuitJS behavior references include `Menus.java`, `ProbeElm.java`, `AmmeterElm.java`, `WattmeterElm.java`, `LabeledNodeElm.java`, `TextElm.java` and `StopTriggerElm.java`.
