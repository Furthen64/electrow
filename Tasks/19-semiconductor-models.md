# 19. Semiconductor models

## Current behavior

Electrow has a Shockley diode, a simplified BJT, a simplified square-law MOSFET with body-diode support and an explicit bulk-terminal variant, a four-terminal Vactrol and a gate-triggered latching SCR. The MOSFET registry includes generic small-signal and power NMOS presets with optional voltage/current rating warnings. These are simplified built-in models, not vendor device models. Custom diode, BJT and MOSFET model definitions are not yet supported; Vactrol and SCR records still lack import support.

## Work

- [x] Add an LED with a current-driven display and a Zener diode with reverse-breakdown behavior. Add named diode presets and map compatible model records and legacy forward-voltage fields without silently substituting defaults. (Still open: custom numeric `dm` model records and LED color/max-brightness import.)
- [x] Add MOSFET body-diode and bulk-terminal behavior with explicit terminal mapping, preserving old simplified model behavior for existing documents.
- [x] Add generic NMOS presets `small-nmos-50v-200ma` and `power-nmos-50v-5a`, plus a Diotec 2N7000 catalog record with datasheet metadata and an approximate Electrow-model fit in `Components/Semiconductors/MOSFET/`. The generic presets use illustrative 50 V / 0.2 A and 50 V / 5 A warning thresholds; the 2N7000 record preserves its 60 V / 0.2 A datasheet ratings. Rating warnings do not clamp simulation, and the 2N7000 fit is not a vendor SPICE model.
- [x] Extend the simplified BJT across cutoff, forward-active and saturation with a two-junction Ebers–Moll model. Use shared BE/BC Shockley parameters, beta-derived equal forward/reverse transport factors, finite exponent limiting and polarity-normalized NPN/PNP behavior. Early effect, junction capacitance and additional presets remain deferred.
- [x] Add an N/P depletion JFET with named gate/source/drain pins and explicit `IDSS` / pinch-off parameters; cover cutoff, linear and saturation regions with polarity-symmetric, finite solver behavior.
- [x] Add a distinct three-terminal NPN/PNP Darlington with high composite gain and a two-junction effective base-emitter drop. Leave legacy `bjt` behavior and stored parameters unchanged.
- [x] Add a three-terminal SCR with anode/cathode/gate pins, gate-current triggering, latching, holding-current dropout and deterministic reset. Its simplified threshold and finite-conductance model is documented in [component-models.md](../Docs/component-models.md).
- [ ] Keep Falstad dump import unsupported for JFET, Darlington and SCR until an existing repository import fixture confirms each dump token and parameter layout. These records currently report `unsupported_record` diagnostics rather than being substituted; see [component-models.md](../Docs/component-models.md).
- [ ] Add remaining common device variants as separate slices: DIAC, TRIAC, varactor, tunnel diode, unijunction and triode when fixtures establish their switching or operating regions. SCR is implemented; its Falstad dump import remains unsupported without a confirming fixture.
- [ ] Support custom diode, BJT and MOSFET model definitions in documents, import and the properties dialog. Report parameters whose physical effects the engine cannot reproduce.
- [ ] Treat fork-specific BJT avalanche and noise as a distinct follow-up with a repeatable seed and hysteresis tests. Track Vactrol placement in [Task 12](12-component-palette-and-properties.md) and dump support in [Task 23](23-subcircuits-examples-and-import-coverage.md).

## Acceptance checks

- [x] Verify LED current is published for the display and a Zener clamps in reverse bias (`11-zener-breakdown.json`, `12-led-forward.json`), and verify MOSFET body-diode paths for complementary polarity and explicit bulk mapping.
- [x] Verify both generic NMOS presets use valid model parameters and that rating exceedances produce nonfatal warnings.
- [x] Verify BJT cutoff leakage, forward-active gain, saturation collector clamping and PNP polarity equivalence; retain the legacy `06-bjt-switching.json` fixture.
- [x] Verify JFET `IDSS`, pinch-off cutoff and N/P polarity symmetry, and Darlington composite gain, two-junction base-emitter behavior and saturation.
- [x] Verify SCR forward blocking, gate-trigger pickup, gate-removed latching, holding-current dropout, reset/repeatability and rejected-step rollback; expose its three named pins and editable thresholds through the standard palette/property path.
- [x] Expose JFET, Darlington and SCR through registry metadata, validation/defaults, schematic placement, named pins and editable properties. No existing import fixture confirms their dump variants, so import remains explicitly unsupported.
- [ ] Round-trip supported named models and compare the imported circuit with an equivalent Electrow-built circuit.

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs), [Falstad element mapping](../engine/src/falstad/elements.rs) and [fixture validation](../engine/tests/validation.rs). The implemented BJT equations, operating-region behavior, remaining simplifications and focused numerical tests are documented in [component-models.md](../Docs/component-models.md). CircuitJS behavior references include `DiodeModel.java`, `LEDElm.java`, `ZenerElm.java`, `TransistorElm.java`, `MosfetElm.java` and `BjtAvalancheModel.java`.
