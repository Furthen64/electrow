# 20. Analog building blocks

## Current behavior

Electrow has independent DC sources and a Vactrol, with no controlled-source, op-amp, comparator or analog-switch models in the registry.

## Work

- [ ] Add VCVS and VCCS, then CCCS and CCVS with a defined controlling-branch reference, signed measurement and import mapping.
- [ ] Add ideal op-amps with selectable input orientation and explicit output limits. Add a comparator and Schmitt trigger with hysteresis, then a realistic op-amp slice with supply pins, finite gain/bandwidth and slew rate.
- [ ] Add analog SPST/SPDT switches and a multiplexer. Define control thresholds, on/off impedance and behavior around transitions.
- [ ] Add a phototransistor optocoupler, comparator with open output, delay buffer, OTA, current conveyors and Norton amplifier in separately verified slices. Add 555, VCO, monostable and phase comparator after their timing behavior is specified.
- [ ] Add LM317 and TL431 examples as reusable circuits after [Task 23](23-subcircuits-examples-and-import-coverage.md) supports subcircuit instances.

## Acceptance checks

- [ ] Check sign and gain for each controlled-source family against a small analytic circuit.
- [ ] Build an inverting amplifier and a follower. Check closed-loop gain, output limiting and recovery. Check both thresholds of a Schmitt trigger across a slow input sweep.
- [ ] Compare a switched signal under known on/off loads. Verify supported analog blocks can be placed, edited, imported and saved.

Electrow entry points are [matrix stamping and state](../engine/src/solver.rs) and [models.rs](../engine/src/models.rs). CircuitJS behavior references include `VCVSElm.java`, `VCCSElm.java`, `CCVSElm.java`, `CCCSElm.java`, `OpAmpElm.java`, `OpAmpRealElm.java`, `SchmittElm.java`, `AnalogSwitchElm.java` and `TimerElm.java`.
