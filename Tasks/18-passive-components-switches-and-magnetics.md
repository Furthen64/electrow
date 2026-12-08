# 18. Passive components, switches and magnetics

## Current behavior

Electrow has ideal RLC and a two-terminal switch with a closed flag and on-resistance. The importers retain basic capacitance, inductance and SPST position while reporting additional state and switch settings they omit.

## Sub-tasks

### 18.1 Capacitors

Complete the capacitor family around the existing ideal capacitor with configured initial voltage and ESR.

Work:

- [x] Add explicit capacitor initial voltage and inductor initial current, with defined reset behavior and import semantics for saved state versus configured initial conditions (configured values only; saved transient state is not imported), plus capacitor ESR.
- [x] Add the polarized capacitor variant, with polarity state in the document, reset and save/reopen behavior, and import semantics for its text/XML records. Text `209` and XML `pc` carry `polarized = 1` and `max_reverse_voltage_v`; exceeding the reverse limit reports a non-stopping `rating_exceeded` diagnostic (the reference stops the run).
- [x] Cover the capacitor's text/XML variants with numeric and placement fixtures under 18.7.

Acceptance checks:

- [x] Check a charged capacitor discharge through reset and save/reopen. Verify an ESR case against a simple equivalent circuit.
- [x] Place and edit a polarized capacitor, verify the edited state survives save/reopen, and report unimplemented variants explicitly on import.

### 18.2 Inductors

Complete the inductor family around the existing ideal inductor with configured initial current.

Work:

- [x] Add explicit capacitor initial voltage and inductor initial current, with defined reset behavior and import semantics for saved state versus configured initial conditions (configured values only; saved transient state is not imported).
- [ ] Add saturation and integration-mode options, with defined reset, save/reopen and import semantics for the associated state.
- [ ] Cover the inductor's text/XML variants with numeric and placement fixtures under 18.7.

Acceptance checks:

- [ ] Check an inductor with nonzero initial current through reset and save/reopen.
- [ ] Verify saturation and integration-mode behavior against a numeric fixture, and check that configured state survives save/reopen.

### 18.3 Potentiometers

Add the interactive controls that make the existing three-terminal potentiometer usable on the schematic.

Work:

- [x] Add a three-terminal potentiometer (wiper ratio 0–1, exposed in the engine/model registry; live widgets and DPDT/make-before-break switches still open).
- [ ] Add live wiper widgets that update the ratio while the simulation runs, with save/reopen and import semantics.
- [ ] Cover the potentiometer's text/XML variants with numeric and placement fixtures under 18.7.

Acceptance checks:

- [ ] Sweep a potentiometer and check voltage at midpoint.
- [ ] Drag a live wiper widget while running and confirm the ratio and circuit readouts update, then survive save/reopen.

### 18.4 Switches

Extend the existing SPST and SPDT switching with momentary and multi-pole variants.

Work:

- [x] Add SPDT (changeover) switching with position 0/1 and per-pole resistance; momentary controls and DPDT still open.
- [ ] Add momentary (push-button) controls and DPDT/make-before-break variants, with defined state on reset, save/reopen and import.
- [ ] Cover the switch text/XML variants with numeric and placement fixtures under 18.7.

Acceptance checks:

- [ ] Exercise momentary and changeover switches while running.
- [ ] Verify DPDT/make-before-break pole order and released state after reset and save/reopen.

### 18.5 Coupled inductors, transformers and transmission lines

Keep the completed magnetic-coupling slice intact while routing its cross-device workflow through 18.7.

Work:

- [x] Add coupled inductors and transformers with explicit polarity and turns ratio; transient fixtures cover polarity, turns ratio and loaded behavior.
- [x] Add tapped/custom transformer windings and lossless transmission lines; custom winding descriptions support variable coils and taps, and transient checks cover transformer ratios plus line delay/reset.
- [ ] Cover the transformer and transmission-line text/XML variants with placement fixtures under 18.7.

Acceptance checks:

- [x] Verify transformer ratio, winding polarity and loaded behavior, custom winding descriptions, and transmission-line delay/reset.

### 18.6 Relays

Add delayed relays on top of the completed standard relay slice.

Work:

- [x] Add relay coil/contact pairs with named pins and a shared `relay_id`, plus an integrated standard SPDT relay. The Rust transient solver owns coil current and pickup/dropout hysteresis: pickup at `|i| >= 20 mA`, dropout below `10 mA`, and latch retention between thresholds; latch transitions occur only on accepted steps. Defaults are 1 kΩ, 0.1 H, 20 mA pickup and 10 mA dropout (contacts default to 1 mΩ). The shared optional document field is backward-compatible with v1 documents; pairs validate as exactly one coil and one contact set. Relay records in Falstad text (`178`, `425`, `426`) and XML (`relay`, `relaycoil`, `relaycontact`) remain explicitly unsupported and are reported by importer diagnostics; Falstad text export reports relay elements as skipped. Their wiring/state mapping is not claimed as supported. Delayed relays remain open.
- [ ] Add delayed relays with explicit timing state, defined reset and save/reopen behavior, and import diagnostics for unsupported timing variants.

Acceptance checks:

- [x] Add relay transient/model checks for coil drive, pickup, dropout hysteresis, NO/NC pin order and deterministic reset. Browser harness covers palette placement, relay property editing, terminal labels and transient use.
- [ ] Verify delayed-relay pickup/dropout timing in a transient fixture and after save/reopen.

### 18.7 Shared placement, pins and import fixtures

Apply one consistent placement/edit and import contract across 18.1–18.6.

Work:

- [ ] Give each supported element named pins, a placement/edit workflow and fixtures for the text/XML variants it claims to import.
- [ ] Report unimplemented variants explicitly through importer diagnostics and keep existing Electrow documents loadable when adding fields.

Acceptance checks:

- [ ] For every element touched by 18.1–18.6, place it from the palette, edit its properties, save/reopen the document, and exercise real text/XML records with numeric fixtures for every claimed variant.

## Reference entry points

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs) and [circuit document types](../engine/src/circuit_doc/types.rs). CircuitJS behavior references include `CapacitorElm.java`, `InductorElm.java`, `PotElm.java`, `Adjustable.java`, `Switch2Elm.java`, `TransformerElm.java`, `TransLineElm.java` and `RelayElm.java`.
