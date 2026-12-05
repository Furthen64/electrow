# 19. Semiconductor models

## Current behavior

Electrow has a Shockley diode, a simplified BJT, a simplified square-law MOSFET with body-diode support and an explicit bulk-terminal variant, and a four-terminal Vactrol. The MOSFET registry includes generic small-signal and power NMOS presets with optional voltage/current rating warnings. These are simplified built-in models, not vendor device models. Custom diode, BJT and MOSFET model definitions are not yet supported; Vactrol records still lack import support.

## Work

- [x] Add an LED with a current-driven display and a Zener diode with reverse-breakdown behavior. Add named diode presets and map compatible model records and legacy forward-voltage fields without silently substituting defaults. (Still open: custom numeric `dm` model records and LED color/max-brightness import.)
- [x] Add MOSFET body-diode and bulk-terminal behavior with explicit terminal mapping, preserving old simplified model behavior for existing documents.
- [x] Add generic NMOS presets `small-nmos-50v-200ma` and `power-nmos-50v-5a`, plus a Diotec 2N7000 catalog record with datasheet metadata and an approximate Electrow-model fit in `Components/Semiconductors/MOSFET/`. The generic presets use illustrative 50 V / 0.2 A and 50 V / 5 A warning thresholds; the 2N7000 record preserves its 60 V / 0.2 A datasheet ratings. Rating warnings do not clamp simulation, and the 2N7000 fit is not a vendor SPICE model.
- [x] Extend the simplified BJT across cutoff, forward-active and saturation with a two-junction Ebers–Moll model. Use shared BE/BC Shockley parameters, beta-derived equal forward/reverse transport factors, finite exponent limiting and polarity-normalized NPN/PNP behavior. Early effect, junction capacitance and additional presets remain deferred.
- [ ] Add common device variants as separate slices. Start with JFET and Darlington, then address SCR, DIAC, TRIAC, varactor, tunnel diode, unijunction and triode when fixtures establish their switching or operating regions.
- [ ] Support custom diode, BJT and MOSFET model definitions in documents, import and the properties dialog. Report parameters whose physical effects the engine cannot reproduce.
- [ ] Treat fork-specific BJT avalanche and noise as a distinct follow-up with a repeatable seed and hysteresis tests. Track Vactrol placement in [Task 12](12-component-palette-and-properties.md) and dump support in [Task 23](23-subcircuits-examples-and-import-coverage.md).

## Acceptance checks

- [x] Verify LED current is published for the display and a Zener clamps in reverse bias (`11-zener-breakdown.json`, `12-led-forward.json`), and verify MOSFET body-diode paths for complementary polarity and explicit bulk mapping.
- [x] Verify both generic NMOS presets use valid model parameters and that rating exceedances produce nonfatal warnings.
- [x] Verify BJT cutoff leakage, forward-active gain, saturation collector clamping and PNP polarity equivalence; retain the legacy `06-bjt-switching.json` fixture.
- [ ] Round-trip supported named models and compare the imported circuit with an equivalent Electrow-built circuit.

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs), [Falstad element mapping](../engine/src/falstad/elements.rs) and [fixture validation](../engine/tests/validation.rs). The implemented BJT equations, operating-region behavior, remaining simplifications and focused numerical tests are documented in [component-models.md](../Docs/component-models.md). CircuitJS behavior references include `DiodeModel.java`, `LEDElm.java`, `ZenerElm.java`, `TransistorElm.java`, `MosfetElm.java` and `BjtAvalancheModel.java`.
