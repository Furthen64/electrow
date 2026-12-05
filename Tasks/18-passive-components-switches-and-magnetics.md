# 18. Passive components, switches and magnetics

## Current behavior

Electrow has ideal RLC and a two-terminal switch with a closed flag and on-resistance. The importers retain basic capacitance, inductance and SPST position while reporting additional state and switch settings they omit.

## Work

- [x] Add explicit capacitor initial voltage and inductor initial current, with defined reset behavior and import semantics for saved state versus configured initial conditions (configured values only; saved transient state is not imported). (Still open in this slice: capacitor ESR and polarized variant, inductor saturation/integration-mode options.)
- [x] Add a three-terminal potentiometer (wiper ratio 0–1, exposed in the engine/model registry; live widgets and DPDT/make-before-break switches still open).
- [x] Add SPDT (changeover) switching with position 0/1 and per-pole resistance; momentary controls and DPDT still open.
- [x] Add coupled inductors and transformers with explicit polarity and turns ratio; transient fixtures cover polarity, turns ratio and loaded behavior.
- [x] Add tapped/custom transformer windings and lossless transmission lines; custom winding descriptions support variable coils and taps, and transient checks cover transformer ratios plus line delay/reset.
- [x] Add relay coil/contact pairs with named pins and a shared `relay_id`, plus an integrated standard SPDT relay. The Rust transient solver owns coil current and pickup/dropout hysteresis: pickup at `|i| >= 20 mA`, dropout below `10 mA`, and latch retention between thresholds; latch transitions occur only on accepted steps. Defaults are 1 kΩ, 0.1 H, 20 mA pickup and 10 mA dropout (contacts default to 1 mΩ). The shared optional document field is backward-compatible with v1 documents; pairs validate as exactly one coil and one contact set. Relay records in Falstad text (`178`, `425`, `426`) and XML (`relay`, `relaycoil`, `relaycontact`) remain explicitly unsupported and are reported by importer diagnostics; Falstad text export reports relay elements as skipped. Their wiring/state mapping is not claimed as supported. Delayed relays and other Task 18 devices remain separate slices.
- [ ] Give each supported element named pins, a placement/edit workflow and fixtures for the text/XML variants it claims to import.

## Acceptance checks

- [ ] Check a charged capacitor discharge and an inductor with nonzero initial current through reset and save/reopen. Verify an ESR case against a simple equivalent circuit.
- [ ] Sweep a potentiometer and check voltage at midpoint. Exercise momentary and changeover switches while running.
- [x] Verify transformer ratio, winding polarity and loaded behavior, custom winding descriptions, and transmission-line delay/reset.
- [x] Add relay transient/model checks for coil drive, pickup, dropout hysteresis, NO/NC pin order and deterministic reset. Browser harness covers palette placement, relay property editing, terminal labels and transient use.

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs) and [circuit document types](../engine/src/circuit_doc/types.rs). CircuitJS behavior references include `CapacitorElm.java`, `InductorElm.java`, `PotElm.java`, `Adjustable.java`, `Switch2Elm.java`, `TransformerElm.java`, `TransLineElm.java` and `RelayElm.java`.
