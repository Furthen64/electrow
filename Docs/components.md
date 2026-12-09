# Component comparison: Falstad / CircuitJS1 vs Electrow

Snapshot: 2026-12-09. This compares the union of the three checked-out Falstad/CircuitJS1
reference forks with the native component registry in Electrow.

Sources: [Falstad list](falstad_components_list.txt) (menu construction in `ref_SEVA77/.../CirSim.java`,
`ref_Vactrol/.../Menus.java`, `ref_LVLabs/.../Menus.java`) and [Electrow list](electrow_components_261209.txt)
(`engine/src/models.rs` `MODELS`, cross-checked against the palette, solver, importers/exporters and Tasks).

## Status key

| Mark | Meaning |
|---|---|
| ✓ | Ported: a native Electrow model with a solver path |
| ◐ | Partial: native but simplified, provisional, or limited to one reference format |
| ✗ | Not ported: no native Electrow model |

Falstad component entries: **145**. Ported ✓ **37**, partial ◐ **18**, not ported ✗ **90**.
Electrow native kinds: **46** (29 complete, 9 native-only, 4 provisional, 2 import-only, 2 partial).

Several Falstad rows map to one Electrow kind (for example NPN/PNP to `bjt`), and several
Electrow kinds have no Falstad menu row (for example `diac`, `triac`, `unijunction`, `varactor`, `triode`,
`vactrol`). 'Ported' refers to model behavior, not to import compatibility: some native models
still reject the corresponding Falstad record (notes below).

## Side-by-side list

|   # | Falstad component (fork)        | Class / dump                                    | Electrow kind        | Ported | Status notes                                                                     |
| --: | ------------------------------- | ----------------------------------------------- | -------------------- | ------ | -------------------------------------------------------------------------------- |
|   1 | Wire                            | `WireElm` / `w`                                 | `wire`               | ✓      | Ideal wire; node merge in analyze                                                |
|   2 | Routed Wire [V+L]               | `RoutedWireElm` / `0 (XML rw)`                  | —                    | ✗      | Plain wire exists; auto-routing geometry not ported                              |
|   3 | Resistor                        | `ResistorElm` / `r`                             | `resistor`           | ✓      | Complete, text + XML                                                             |
|   4 | Capacitor                       | `CapacitorElm` / `c`                            | `capacitor`          | ✓      | Trapezoidal companion                                                            |
|   5 | Capacitor (polarized)           | `PolarCapacitorElm` / `209`                     | `capacitor`          | ✓      | Polarized variant via polarized=1, rating warning                                |
|   6 | Inductor                        | `InductorElm` / `l`                             | `inductor`           | ◐      | Trapezoidal/BE; saturation and integration mode provisional                      |
|   7 | Switch                          | `SwitchElm` / `s`                               | `switch`             | ✓      | SPST small-R model                                                               |
|   8 | Push Switch                     | `PushSwitchElm` / `s (SwitchElm)`               | `switch`             | ✓      | Momentary preset of switch                                                       |
|   9 | SPDT Switch                     | `Switch2Elm` / `S`                              | `switch_spdt`        | ◐      | Native complete; Falstad S linked/center-off records unsupported                 |
|  10 | DPDT Switch                     | `DPDTSwitchElm` / `429`                         | `switch_dpdt`        | ◐      | Two ganged poles; overlap behavior provisional                                   |
|  11 | Make-Before-Break Switch        | `MBBSwitchElm` / `416`                          | `switch_dpdt`        | ◐      | Make-before-break overlap provisional                                            |
|  12 | Potentiometer                   | `PotElm` / `174`                                | `potentiometer`      | ◐      | Native wiper divider; import only, no export, live slider deferred               |
|  13 | Transformer                     | `TransformerElm` / `T`                          | `transformer`        | ✓      | Two coupled windings                                                             |
|  14 | Tapped Transformer              | `TappedTransformerElm` / `169`                  | `tapped_transformer` | ✓      | Three-winding companion                                                          |
|  15 | Custom Transformer              | `CustomTransformerElm` / `406`                  | `custom_transformer` | ✓      | Dynamic winding description                                                      |
|  16 | Transmission Line               | `TransLineElm` / `171`                          | `transmission_line`  | ✓      | Lossless delay history; loss token ignored on import                             |
|  17 | Relay                           | `RelayElm` / `178`                              | `relay_spdt`         | ◐      | Integrated coil/contacts; pickup/dropout delays provisional, records unsupported |
|  18 | Relay Coil                      | `RelayCoilElm` / `425`                          | `relay_coil`         | ◐      | R-L coil with hysteresis; delays provisional, records unsupported                |
|  19 | Relay Contact                   | `RelayContactElm` / `426`                       | `relay_contact`      | ✓      | Native NO/NC driven by paired coil; reference relay records unsupported          |
|  20 | Photoresistor                   | `LDRElm` / `374`                                | —                    | ✗      | LDRElm is contributor-only; provenance unresolved (Docs/fork-features.md)        |
|  21 | Thermistor                      | `ThermistorNTCElm` / `350`                      | —                    | ✗      | No NTC thermistor model                                                          |
|  22 | Memristor                       | `MemristorElm` / `m`                            | —                    | ✗      | No memristor model                                                               |
|  23 | Spark Gap                       | `SparkGapElm` / `187`                           | —                    | ✗      | No spark-gap model                                                               |
|  24 | Fuse                            | `FuseElm` / `404`                               | —                    | ✗      | No fuse model                                                                    |
|  25 | Crystal                         | `CrystalElm` / `412`                            | —                    | ✗      | No crystal model                                                                 |
|  26 | Cross Switch                    | `CrossSwitchElm` / `430`                        | —                    | ✗      | No cross-switch element                                                          |
|  27 | Gyrator [V+L]                   | `GyratorElm` / `0 (XML Gyrator)`                | —                    | ✗      | No gyrator model                                                                 |
|  28 | Ground                          | `GroundElm` / `g`                               | `ground`             | ✓      | Global node 0                                                                    |
|  29 | Voltage Source (2-terminal)     | `DCVoltageElm` / `v (VoltageElm)`               | `voltage_source`     | ✓      | Ideal independent DC source                                                      |
|  30 | A/C Voltage Source (2-terminal) | `ACVoltageElm` / `v (VoltageElm)`               | `sine_source`        | ✓      | AC Voltage Source; square/triangle/sawtooth/pulse variants complete              |
|  31 | Voltage Source (1-terminal)     | `RailElm` / `R`                                 | `voltage_rail`       | ✓      | Ground-referenced DC rail with presets                                           |
|  32 | A/C Voltage Source (1-terminal) | `ACRailElm` / `R (RailElm)`                     | —                    | ✗      | No 1-terminal AC rail; Falstad R waveform 1 is rejected on import                |
|  33 | Square Wave Source (1-terminal) | `SquareRailElm` / `R (RailElm)`                 | —                    | ✗      | No 1-terminal square rail; Falstad R waveform 2 without clock flag is rejected   |
|  34 | Clock                           | `ClockElm` / `R (RailElm)`                      | `clock_source`       | ✓      | Ground-referenced clock with duty cycle                                          |
|  35 | A/C Sweep                       | `SweepElm` / `170`                              | `sweep_source`       | ✓      | Analytic linear/log/bidirectional sweep                                          |
|  36 | Battery [V]                     | `BatteryElm` / `0 (XML Battery)`                | `voltage_rail`       | ◐      | Battery preset only; no state-of-charge R0/R1/C1 model (Vactrol fork)            |
|  37 | Variable Voltage                | `VarRailElm` / `172`                            | `variable_rail`      | ◐      | Live-editable rail; text only, no XML mapping                                    |
|  38 | Antenna                         | `AntennaElm` / `A`                              | —                    | ✗      | No antenna element                                                               |
|  39 | AM Source                       | `AMElm` / `200`                                 | `am_source`          | ✓      | Sine carrier × sine envelope                                                     |
|  40 | FM Source                       | `FMElm` / `201`                                 | `fm_source`          | ✓      | Analytic integrated phase                                                        |
|  41 | Current Source                  | `CurrentElm` / `i`                              | `current_source`     | ✓      | Optional tanh voltage compliance                                                 |
|  42 | Noise Generator                 | `NoiseElm` / `R (legacy n)`                     | `noise_source`       | ✓      | Seeded one-sample-per-step noise; R waveform 6 mapped                            |
|  43 | Audio Input                     | `AudioInputElm` / `411`                         | —                    | ✗      | No microphone/audio input (Task 24)                                              |
|  44 | Data Input                      | `DataInputElm` / `424`                          | —                    | ✗      | No data input element (Task 24)                                                  |
|  45 | External Voltage (JavaScript)   | `ExtVoltageElm` / `418`                         | —                    | ✗      | No script-driven external voltage (Task 24)                                      |
|  46 | Analog Output                   | `OutputElm` / `O`                               | —                    | ✗      | No schematic analog-output element; scope channels are the readout path          |
|  47 | LED                             | `LEDElm` / `162`                                | `led`                | ✓      | Shockley LED with current-driven display                                         |
|  48 | Lamp                            | `LampElm` / `181`                               | —                    | ✗      | No lamp model                                                                    |
|  49 | Text                            | `TextElm` / `x`                                 | —                    | ✗      | No schematic text annotation (Task 22)                                           |
|  50 | Box                             | `BoxElm` / `b`                                  | —                    | ✗      | No box drawing annotation (Task 22)                                              |
|  51 | Line                            | `LineElm` / `423`                               | —                    | ✗      | No line drawing annotation (Task 22)                                             |
|  52 | Labeled Node                    | `LabeledNodeElm` / `207`                        | —                    | ✗      | Named-node metadata not imported (Task 23)                                       |
|  53 | Voltmeter/Scope Probe           | `ProbeElm` / `p`                                | —                    | ◐      | Scope Probe tool and cursor readouts, but no schematic probe element             |
|  54 | Ohmmeter                        | `OhmMeterElm` / `216`                           | —                    | ✗      | No resistance measurement element                                                |
|  55 | Ammeter                         | `AmmeterElm` / `370`                            | —                    | ◐      | Scope channels support A units; no ammeter element                               |
|  56 | Wattmeter                       | `WattmeterElm` / `420`                          | —                    | ◐      | Scope channels support W units; no wattmeter element                             |
|  57 | Test Point                      | `TestPointElm` / `368`                          | —                    | ✗      | No persistent test point annotation (Task 22)                                    |
|  58 | Decimal Display                 | `DecimalDisplayElm` / `419`                     | —                    | ✗      | No decimal display element                                                       |
|  59 | Instruction Display [V+L]       | `InstructionDisplayElm` / `0 (XML ins)`         | —                    | ✗      | No instruction display (V+L fork)                                                |
|  60 | LED Array                       | `LEDArrayElm` / `405`                           | —                    | ✗      | No LED array/bus indicator                                                       |
|  61 | Data Export                     | `DataRecorderElm` / `210`                       | —                    | ◐      | Scope CSV export covers data capture; no schematic recorder element              |
|  62 | Audio Output                    | `AudioOutputElm` / `211`                        | —                    | ✗      | Audio output deferred (Docs/fork-features.md, Task 24)                           |
|  63 | Stop Trigger                    | `StopTriggerElm` / `408`                        | —                    | ◐      | Scope trigger controls exist; no schematic stop-trigger element                  |
|  64 | DC Motor                        | `DCMotorElm` / `415`                            | —                    | ✗      | No DC motor model                                                                |
|  65 | 3-Phase Motor                   | `ThreePhaseMotorElm` / `427`                    | —                    | ✗      | No three-phase motor model                                                       |
|  66 | Diode                           | `DiodeElm` / `d`                                | `diode`              | ✓      | Implicit Shockley Newton with presets and custom card                            |
|  67 | Zener Diode                     | `ZenerElm` / `z`                                | `zener`              | ✓      | Translated-exponential breakdown                                                 |
|  68 | Transistor (bipolar, NPN)       | `NTransistorElm` / `t (TransistorElm)`          | `bjt`                | ✓      | Simplified two-junction Ebers–Moll, NPN                                          |
|  69 | Transistor (bipolar, PNP)       | `PTransistorElm` / `t (TransistorElm)`          | `bjt`                | ✓      | Simplified two-junction Ebers–Moll, PNP                                          |
|  70 | MOSFET (N-Channel)              | `NMosfetElm` / `f (MosfetElm)`                  | `mosfet`             | ✓      | Square-law NMOS with optional body diode                                         |
|  71 | MOSFET (P-Channel)              | `PMosfetElm` / `f (MosfetElm)`                  | `mosfet`             | ✓      | Square-law PMOS with optional body diode                                         |
|  72 | JFET (N-Channel)                | `NJfetElm` / `j (JfetElm)`                      | `jfet`               | ◐      | Shockley depletion JFET; import only, no export, custom cards unsupported        |
|  73 | JFET (P-Channel)                | `PJfetElm` / `j (JfetElm)`                      | `jfet`               | ◐      | P-channel JFET; import only                                                      |
|  74 | SCR                             | `SCRElm` / `177`                                | `scr`                | ◐      | Native latch; text record partial, XML unsupported                               |
|  75 | DIAC                            | `DiacElm` / `203`                               | `diac`               | ✓      | Native bidirectional breakover latch; no reference mapping                       |
|  76 | TRIAC                           | `TriacElm` / `206`                              | `triac`              | ✓      | Native gate-triggered bidirectional latch; no reference mapping                  |
|  77 | Darlington Pair (NPN)           | `NDarlingtonElm` / `400 (DarlingtonElm)`        | `darlington`         | ✓      | Native composite-gain model; Falstad dump 400 unsupported                        |
|  78 | Darlington Pair (PNP)           | `PDarlingtonElm` / `400 (DarlingtonElm)`        | `darlington`         | ✓      | Native PNP composite-gain model                                                  |
|  79 | Varactor/Varicap                | `VaractorElm` / `176`                           | `varactor`           | ✓      | Charge-consistent reverse-bias depletion capacitor                               |
|  80 | Tunnel Diode                    | `TunnelDiodeElm` / `175`                        | `tunnel_diode`       | ✓      | Fixed I-V with negative differential resistance                                  |
|  81 | Triode                          | `TriodeElm` / `173`                             | `triode`             | ✓      | Child–Langmuir grid-controlled tube; grid current omitted                        |
|  82 | Unijunction Transistor          | `UnijunctionElm` / `417`                        | `unijunction`        | ✓      | Peak-triggered emitter latch with interbase resistance                           |
|  83 | Op Amp (ideal, - on top)        | `OpAmpElm` / `a`                                | —                    | ✗      | Ideal op-amp missing (Task 20)                                                   |
|  84 | Op Amp (ideal, + on top)        | `OpAmpSwapElm` / `a (OpAmpElm)`                 | —                    | ✗      | Pin-swapped ideal op-amp missing (Task 20)                                       |
|  85 | Op Amp (real)                   | `OpAmpRealElm` / `409`                          | —                    | ✗      | Real 741/LM324 op-amp composite missing (Task 20)                                |
|  86 | Analog Switch (SPST)            | `AnalogSwitchElm` / `159`                       | —                    | ✗      | Analog SPST switch missing (Task 20)                                             |
|  87 | Analog Switch (SPDT)            | `AnalogSwitch2Elm` / `160`                      | —                    | ✗      | Analog SPDT switch missing (Task 20)                                             |
|  88 | Analog Multiplexer [V+L]        | `AnalogMuxElm` / `432`                          | —                    | ✗      | Analog multiplexer missing (V+L fork, Task 20)                                   |
|  89 | Tristate Buffer                 | `TriStateElm` / `180`                           | —                    | ✗      | Tristate buffer missing (Task 21)                                                |
|  90 | Schmitt Trigger                 | `SchmittElm` / `182`                            | —                    | ✗      | Schmitt trigger missing (Task 20)                                                |
|  91 | Schmitt Trigger (Inverting)     | `InvertingSchmittElm` / `183`                   | —                    | ✗      | Inverting Schmitt trigger missing (Task 20)                                      |
|  92 | Delay Buffer                    | `DelayBufferElm` / `422`                        | —                    | ✗      | Delay buffer missing (Task 21)                                                   |
|  93 | CCII+                           | `CC2Elm` / `179`                                | —                    | ✗      | CCII+ current conveyor missing (Task 20)                                         |
|  94 | CCII-                           | `CC2NegElm` / `179 (CC2Elm)`                    | —                    | ✗      | CCII- current conveyor missing (Task 20)                                         |
|  95 | Comparator (Hi-Z/GND output)    | `ComparatorElm` / `401`                         | —                    | ✗      | Comparator composite missing (Task 20)                                           |
|  96 | OTA (LM13700 style)             | `OTAElm` / `402`                                | —                    | ✗      | OTA LM13700 composite missing (Task 20)                                          |
|  97 | Norton Amp (LM3900) [V]         | `NortonAmpElm` / `0 (XML nor)`                  | —                    | ✗      | Norton amp LM3900 missing (Vactrol fork, Task 20)                                |
|  98 | VCVS                            | `VCVSElm` / `212`                               | —                    | ✗      | VCVS missing (Task 20)                                                           |
|  99 | VCCS                            | `VCCSElm` / `213`                               | —                    | ✗      | VCCS missing (Task 20)                                                           |
| 100 | CCVS                            | `CCVSElm` / `214`                               | —                    | ✗      | CCVS missing (Task 20)                                                           |
| 101 | CCCS                            | `CCCSElm` / `215`                               | —                    | ✗      | CCCS missing (Task 20)                                                           |
| 102 | Optocoupler                     | `OptocouplerElm` / `407`                        | —                    | ✗      | Phototransistor optocoupler missing (Task 20); Vactrol is a different device     |
| 103 | Vactrol (LED/LDR) [V]           | `VactrolElm` / `391`                            | `vactrol`            | ✓      | Native LED/LDR optocoupler from the Vactrol fork; dump 391 not importable        |
| 104 | Time Delay Relay                | `TimeDelayRelayElm` / `414`                     | `relay_spdt`         | ◐      | Covered by relay delay/filter params; provisional, no reference mapping          |
| 105 | LM317                           | `CustomCompositeElm:~LM317-v2` / `410`          | —                    | ✗      | LM317 packaged subcircuit unsupported                                            |
| 106 | TL431                           | `CustomCompositeElm:~TL431` / `410`             | —                    | ✗      | TL431 packaged subcircuit unsupported                                            |
| 107 | Motor Protection Switch         | `MotorProtectionSwitchElm` / `428`              | —                    | ✗      | Motor protection switch missing                                                  |
| 108 | Subcircuit Instance             | `CustomCompositeElm` / `410`                    | —                    | ✗      | User subcircuits not implemented (Task 23)                                       |
| 109 | Logic Input                     | `LogicInputElm` / `L`                           | —                    | ✗      | Logic input missing (Task 21)                                                    |
| 110 | Logic Output                    | `LogicOutputElm` / `M`                          | —                    | ✗      | Logic output missing (Task 21)                                                   |
| 111 | Bus Input [V+L]                 | `BusLogicInputElm` / `0 (XML bli)`              | —                    | ✗      | Bus logic input missing (V+L fork, Task 21)                                      |
| 112 | Inverter                        | `InverterElm` / `I`                             | —                    | ✗      | Inverter missing (Task 21)                                                       |
| 113 | NAND Gate                       | `NandGateElm` / `151`                           | —                    | ✗      | NAND missing (Task 21)                                                           |
| 114 | NOR Gate                        | `NorGateElm` / `153`                            | —                    | ✗      | NOR missing (Task 21)                                                            |
| 115 | AND Gate                        | `AndGateElm` / `150`                            | —                    | ✗      | AND missing (Task 21)                                                            |
| 116 | OR Gate                         | `OrGateElm` / `152`                             | —                    | ✗      | OR missing (Task 21)                                                             |
| 117 | XOR Gate                        | `XorGateElm` / `154`                            | —                    | ✗      | XOR missing (Task 21)                                                            |
| 118 | XNOR Gate [V+L]                 | `XnorGateElm` / `431`                           | —                    | ✗      | XNOR missing (V+L fork, Task 21)                                                 |
| 119 | D Flip-Flop                     | `DFlipFlopElm` / `155`                          | —                    | ✗      | D flip-flop missing (Task 21)                                                    |
| 120 | JK Flip-Flop                    | `JKFlipFlopElm` / `156`                         | —                    | ✗      | JK flip-flop missing (Task 21)                                                   |
| 121 | T Flip-Flop                     | `TFlipFlopElm` / `193`                          | —                    | ✗      | T flip-flop missing (Task 21)                                                    |
| 122 | 7 Segment LED                   | `SevenSegElm` / `157`                           | —                    | ✗      | Seven-segment display missing (Task 21)                                          |
| 123 | 7 Segment Decoder               | `SevenSegDecoderElm` / `197`                    | —                    | ✗      | Seven-segment decoder missing (Task 21)                                          |
| 124 | Multiplexer                     | `MultiplexerElm` / `184`                        | —                    | ✗      | Multiplexer missing (Task 21)                                                    |
| 125 | Demultiplexer                   | `DeMultiplexerElm` / `185`                      | —                    | ✗      | Demultiplexer missing (Task 21)                                                  |
| 126 | SIPO shift register             | `SipoShiftElm` / `189`                          | —                    | ✗      | SIPO shift register missing (Task 21)                                            |
| 127 | PISO shift register             | `PisoShiftElm` / `186`                          | —                    | ✗      | PISO shift register missing (Task 21)                                            |
| 128 | Counter                         | `CounterElm` / `164`                            | —                    | ✗      | Counter missing (Task 21)                                                        |
| 129 | Counter w/ Load                 | `Counter2Elm` / `421`                           | —                    | ✗      | Counter with load missing (Task 21)                                              |
| 130 | Ring Counter                    | `DecadeElm -> RingCounterElm` / `163`           | —                    | ✗      | Ring counter missing (Task 21)                                                   |
| 131 | Latch / Latch/Register          | `LatchElm` / `168`                              | —                    | ✗      | Latch/register missing (Task 21)                                                 |
| 132 | Sequence generator              | `SeqGenElm` / `188`                             | —                    | ✗      | Sequence generator missing (Task 21)                                             |
| 133 | Adder                           | `FullAdderElm` / `196`                          | —                    | ✗      | Adder missing (Task 21)                                                          |
| 134 | Half Adder                      | `HalfAdderElm` / `195`                          | —                    | ✗      | Half adder missing (Task 21)                                                     |
| 135 | Custom Logic                    | `UserDefinedLogicElm -> CustomLogicElm` / `208` | —                    | ✗      | Custom logic missing (Task 21)                                                   |
| 136 | Static RAM                      | `SRAMElm` / `413`                               | —                    | ✗      | Static RAM missing (Task 21)                                                     |
| 137 | ROM [V+L]                       | `ROMElm` / `436`                                | —                    | ✗      | ROM missing (V+L fork, Task 21)                                                  |
| 138 | Bus Transceiver [V+L]           | `BusTransceiverElm` / `0 (XML BusTransceiver)`  | —                    | ✗      | Bus transceiver missing (V+L fork, Task 21)                                      |
| 139 | Bus Splitter [V+L]              | `BusSplitterElm` / `433 (XML bs)`               | —                    | ✗      | Bus splitter missing (V+L fork, Task 21)                                         |
| 140 | 555 Timer                       | `TimerElm` / `165`                              | —                    | ✗      | 555 timer missing (Task 20)                                                      |
| 141 | Phase Comparator                | `PhaseCompElm` / `161`                          | —                    | ✗      | Phase comparator missing (Task 20)                                               |
| 142 | DAC                             | `DACElm` / `166`                                | —                    | ✗      | DAC missing (Task 21)                                                            |
| 143 | ADC                             | `ADCElm` / `167`                                | —                    | ✗      | ADC missing (Task 21)                                                            |
| 144 | VCO                             | `VCOElm` / `158`                                | —                    | ✗      | VCO missing (Task 20)                                                            |
| 145 | Monostable                      | `MonostableElm` / `194`                         | —                    | ✗      | Monostable missing (Task 20)                                                     |

## Electrow kinds without a direct Falstad menu row

| Electrow kind | Label | Status | Notes |
|---|---|---|---|
| `diac` | DIAC | ✓ | Native simplified bidirectional breakover switch (Falstad DIAC dump 203 is not imported) |
| `triac` | TRIAC | ✓ | Native simplified gate-triggered bidirectional latch (dump 206 not imported) |
| `unijunction` | Unijunction transistor | ✓ | Native peak-triggered emitter switch (dump 417 not imported) |
| `varactor` | Varactor | ✓ | Native charge-consistent reverse-bias capacitor (dump 176 not imported) |
| `triode` | Triode | ✓ | Native Child–Langmuir tube model (dump 173 not imported) |
| `vactrol` | Vactrol | ✓ | Native from Vactrol fork; fork dump 391 remains unsupported |
| `darlington` | Darlington | ✓ | Native composite-gain model; Falstad nested dump 400 unsupported |
| `switch_spdt` | SPDT switch | ◐ | Native; Falstad linked/center-off S records unsupported |
| `relay_contact` | Relay contacts | ✓ | Native contact half; Falstad 425/426 records unsupported |
| `mosfet_body` | MOSFET (bulk) | ✓ | Native four-terminal variant; Falstad body flag maps from f |

## Not counted as components

Falstad also exposes drag modes (Drag All, Drag Row, Drag Column, Drag Selected, Drag Post,
Select/Drag Sel) and a Scope element created through scope actions. These are UI/mouse modes
or scope artifacts, not placeable circuit models. Electrow has scope cursor/measure controls
and a Probe tool instead of schematic meter elements.

## Where the remaining gaps are tracked

- [Task 20](../../Tasks/20-analog-building-blocks.md): controlled sources, op-amps, comparators, analog switches/mux, OTA, current conveyors, 555/VCO/monostable.
- [Task 21](../../Tasks/21-logic-and-mixed-signal-components.md): gates, flip-flops, counters, registers, ADC/DAC, memory and buses.
- [Task 22](../../Tasks/22-instruments-annotations-and-presentation.md): meters, test points, annotations and scope presentation.
- [Task 23](../../Tasks/23-subcircuits-examples-and-import-coverage.md): subcircuits and import coverage.
- [Task 24](../../Tasks/24-audio-data-and-embedding.md): sampled inputs, data recorder, audio I/O and embedding.
- [Docs/fork-features.md](fork-features.md): Vactrol adopted; BJT avalanche/noise and audio export deferred; LVLabs theming rejected; contributor-only LDRElm held pending provenance.
- [Docs/component-models.md](component-models.md): implemented model equations, parameters and explicit physics simplifications.

