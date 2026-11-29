# 21. Logic and mixed-signal components

## Current behavior

The Rust registry has no logic gates, digital state or conversion devices. The browser has no logic pins or digital readout. CircuitJS has dedicated gates, configurable chips and analog/digital interface elements.

## Work

- [ ] Specify logic thresholds, output levels and impedance, high-impedance state, clock edge handling and behavior on floating inputs. Keep digital state in Rust and preserve deterministic updates through rejected steps and reset.
- [ ] Add clickable logic input and output, inverter, AND/OR/NAND/NOR/XOR/XNOR, and configurable gate input counts where supported. Add tri-state outputs and bus input/splitter/transceiver once single-bit behavior is consistent.
- [ ] Add D, JK and T flip-flops, latches, counters, shift registers, mux/demux, adders and sequence generators. Add seven-segment display and decoder and mark pin roles in the editor.
- [ ] Add ADC and DAC with defined voltage ranges, quantization, pin order and conversion timing. Follow with ROM, SRAM and bounded user-defined logic once document support and validation are in place.
- [ ] Import supported gate and chip records and verify pin order for differing input counts, orientation and inversion.

## Acceptance checks

- [ ] Verify gate truth tables and a floating or disabled output driven by a pull-up. Test voltage thresholds using an analog input.
- [ ] Verify a flip-flop and counter clocked by [Task 17](17-sources-and-waveforms.md). Repeat with adaptive stepping and reset and check the same state sequence.
- [ ] Simulate an ADC-to-DAC loop through known code boundaries and round-trip a digital example with the same pin connections and display output.

Electrow entry points are [model registry](../engine/src/models.rs), [simulation state](../engine/src/solver.rs) and [schematic symbols](../web/js/symbols.js). CircuitJS behavior references include `GateElm.java`, `LogicInputElm.java`, `LogicOutputElm.java`, `ChipElm.java`, `DFlipFlopElm.java`, `CounterElm.java`, `ADCElm.java` and `DACElm.java`.
