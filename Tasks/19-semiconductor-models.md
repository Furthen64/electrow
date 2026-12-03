# 19. Semiconductor models

## Current behavior

Electrow has a Shockley diode, a simplified BJT, a simplified square-law MOSFET and a four-terminal Vactrol. BJT and MOSFET polarity already exist in the registry. The importers reject unsupported custom diode/BJT models and MOSFET body-diode variants. Vactrol records still lack import support.

## Work

- [x] Add an LED with a current-driven display and a Zener diode with reverse-breakdown behavior. Add named diode presets and map compatible model records and legacy forward-voltage fields without silently substituting defaults. (Still open: custom numeric `dm` model records and LED color/max-brightness import.)
- [x] Add MOSFET body-diode and bulk-terminal behavior with explicit terminal mapping, preserving old simplified model behavior for existing documents.
- [ ] Extend BJT behavior incrementally across cutoff, forward-active and saturation, then evaluate Early effect, junction capacitance and additional presets.
- [ ] Add common device variants as separate slices. Start with JFET and Darlington, then address SCR, DIAC, TRIAC, varactor, tunnel diode, unijunction and triode when fixtures establish their switching or operating regions.
- [ ] Support custom diode, BJT and MOSFET model definitions in documents, import and the properties dialog. Report parameters whose physical effects the engine cannot reproduce.
- [ ] Treat fork-specific BJT avalanche and noise as a distinct follow-up with a repeatable seed and hysteresis tests. Track Vactrol placement in [Task 12](12-component-palette-and-properties.md) and dump support in [Task 23](23-subcircuits-examples-and-import-coverage.md).

## Acceptance checks

- [x] Verify LED current is published for the display and a Zener clamps in reverse bias (`11-zener-breakdown.json`, `12-led-forward.json`), and verify MOSFET body-diode paths for complementary polarity and explicit bulk mapping.
- [ ] Verify BJT cutoff, gain and saturation against documented model values and confirm legacy transistor fixtures still pass.
- [ ] Round-trip supported named models and compare the imported circuit with an equivalent Electrow-built circuit.

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs), [Falstad element mapping](../engine/src/falstad/elements.rs) and [fixture validation](../engine/tests/validation.rs). CircuitJS behavior references include `DiodeModel.java`, `LEDElm.java`, `ZenerElm.java`, `TransistorElm.java`, `MosfetElm.java` and `BjtAvalancheModel.java`.
