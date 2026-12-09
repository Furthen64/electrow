# 19. Semiconductor models

## Current behavior

Electrow has parameterized Shockley diode/Zener/LED models, a simplified BJT, a simplified square-law MOSFET with body-diode support and an explicit bulk-terminal variant, a four-terminal Vactrol, a depletion-mode JFET, a Darlington approximation and a gate-triggered latching SCR. Custom diode model values import from reference definitions and are editable as model parameters on the element. Custom BJT/MOSFET model definitions are not yet supported; Darlington records still lack import support.

## Work

- [x] Add an LED with a current-driven display and a Zener diode with reverse-breakdown behavior. Add named diode presets (1N5711, 1N5712, BAT85, 1N4004 and 1N4148) with series resistance, and map compatible model records and legacy forward-voltage fields without silently substituting defaults. LED color and maximum-brightness current import, affect the display and round-trip through text/XML.
- [x] Add MOSFET body-diode and bulk-terminal behavior with explicit terminal mapping, preserving old simplified model behavior for existing documents.
- [x] Add generic NMOS presets `small-nmos-50v-200ma` and `power-nmos-50v-5a`, plus a Diotec 2N7000 catalog record with datasheet metadata and an approximate Electrow-model fit in `Components/Semiconductors/MOSFET/`. The generic presets use illustrative 50 V / 0.2 A and 50 V / 5 A warning thresholds; the 2N7000 record preserves its 60 V / 0.2 A datasheet ratings. Rating warnings do not clamp simulation, and the 2N7000 fit is not a vendor SPICE model.
- [x] Extend the simplified BJT across cutoff, forward-active and saturation with a two-junction Ebers–Moll model. Use shared BE/BC Shockley parameters, beta-derived equal forward/reverse transport factors, finite exponent limiting and polarity-normalized NPN/PNP behavior. Early effect, junction capacitance and additional presets remain deferred.
- [x] Add an N/P depletion JFET with named gate/source/drain pins and explicit `IDSS` / pinch-off parameters; cover cutoff, linear and saturation regions with polarity-symmetric, finite solver behavior.
- [x] Add a distinct three-terminal NPN/PNP Darlington with high composite gain and a two-junction effective base-emitter drop. Leave legacy `bjt` behavior and stored parameters unchanged.
- [x] Add a three-terminal SCR with anode/cathode/gate pins, gate-current triggering, latching, holding-current dropout and deterministic reset. Its simplified threshold and finite-conductance model is documented in [component-models.md](../Docs/component-models.md).
- [x] Import legacy JFET text (`j`) and XML (`<j>`) records using the verified `vt`/`beta` layout and three MOSFET-style posts. Map `IDSS = beta * |vt|² / 2`, pinch-off to `|vt|`, and channel polarity from flag bit 0. Hand-authored paired fixtures are checked against the checked-out CircuitJS `tests/jfet1.txt` record layout; custom JFET model names remain unsupported.
- [x] Import and export the confirmed Falstad SCR dump record (`177`) with trigger current, holding current and gate resistance; ignore saved transient voltages with an explicit warning. The fixture follows the checked-out `SCRElm.dump()` layout. Darlington import remains unsupported because its type `400` record embeds nested composite element dumps; see [component-models.md](../Docs/component-models.md).
- [x] Import Falstad `34` and XML `<dm>` custom diode definitions, apply supported saturation current, series resistance, emission and breakdown values to diode/LED/Zener elements, expose them through editable model parameters and persist/export those values. Warn when the editor-only flags or forward-current hint are omitted.
- [ ] Add remaining common device variants as separate slices: DIAC, TRIAC, varactor, tunnel diode, unijunction and triode when fixtures establish their switching or operating regions.
- [ ] Support custom BJT and MOSFET model definitions in documents, import and the properties dialog. Report parameters whose physical effects the engine cannot reproduce.
- [ ] Treat fork-specific BJT avalanche and noise as a distinct follow-up with a repeatable seed and hysteresis tests. Track Vactrol placement in [Task 12](12-component-palette-and-properties.md) and dump support in [Task 23](23-subcircuits-examples-and-import-coverage.md).

## Acceptance checks

- [x] Verify LED current is published for the display and a Zener clamps in reverse bias (`11-zener-breakdown.json`, `12-led-forward.json`), and verify MOSFET body-diode paths for complementary polarity and explicit bulk mapping.
- [x] Verify both generic NMOS presets use valid model parameters and that rating exceedances produce nonfatal warnings.
- [x] Verify BJT cutoff leakage, forward-active gain, saturation collector clamping and PNP polarity equivalence; retain the legacy `06-bjt-switching.json` fixture.
- [x] Verify JFET `IDSS`, pinch-off cutoff and N/P polarity symmetry, and Darlington composite gain, two-junction base-emitter behavior and saturation.
- [x] Verify SCR forward blocking, gate-trigger pickup, gate-removed latching, holding-current dropout, reset/repeatability and rejected-step rollback; expose its three named pins and editable thresholds through the standard palette/property path.
- [x] Expose JFET, Darlington and SCR through registry metadata, validation/defaults, schematic placement, named pins and editable properties. Darlington import remains unsupported pending a decoder for nested composite element dumps.
- [x] Import legacy JFET records in Falstad text and XML and round-trip their mapped model parameters through native document serialization.
- [x] Import LED color and maximum-brightness current from text/XML, render the configured color and brightness scaling, and round-trip both settings through both exporters.
- [x] Round-trip a supported named diode model and compare the imported circuit with an equivalent Electrow-built circuit. Text and XML 1N5711 fixtures both match the named preset parameters, survive native document serialization, and produce identical node voltages and diode current after stepping.
- [x] Apply series resistance in diode, LED and Zener models; include CircuitJS series-resistance values in named diode presets and verify the solver's terminal current/voltage relation.
- [x] Import and re-export the reference SCR dump token and threshold fields from a fixture based on `SCRElm.dump()`, match its snapped gate post, and report saved transient voltages as not imported.
- [x] Import and round-trip custom diode model definitions in Falstad text and XML; verify editable native parameters for all supported electrical fields and explicit warnings for editor-only model metadata.

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs), [Falstad element mapping](../engine/src/falstad/elements.rs) and [fixture validation](../engine/tests/validation.rs). The implemented BJT equations, operating-region behavior, remaining simplifications and focused numerical tests are documented in [component-models.md](../Docs/component-models.md). CircuitJS behavior references include `DiodeModel.java`, `LEDElm.java`, `ZenerElm.java`, `TransistorElm.java`, `MosfetElm.java` and `BjtAvalancheModel.java`.
