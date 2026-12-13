# 27. Component pin alignment

Every electrical pin on a component placed in the schematic editor should land on a grid intersection. Both coordinates must be multiples of the editor’s 20-unit grid. A wire that reaches an off-grid pin still leaves that pin off-grid.

## Current inventory

The table covers all 84 palette entries and the Wire tool across all 73 registered component kinds. **Yes** means every pin in a new placement sits on the grid. The [placement regression](../tests/test_circuit.mjs) checks each palette entry at 81 grid anchors and verifies distinct terminals after placement, duplication, movement, rotation and mirroring. The notes record where the original audit at `8ad7a51` found off-grid pins.

| Component | Palette group or entry point | Model | Pins match grid? | Audit notes |
| --- | --- | --- | --- | --- |
| Capacitor | Common | `capacitor` | Yes | — |
| Diode | Common | `diode` | Yes | — |
| DPDT switch (provisional) | Common | `switch_dpdt` | Yes | — |
| Ground | Common | `ground` | Yes | — |
| Inductor | Common | `inductor` | Yes | — |
| LED | Common | `led` | Yes | — |
| Momentary push-button | Common | `switch` | Yes | — |
| NMOS | Common | `mosfet` | Yes | — |
| NPN | Common | `bjt` | Yes | — |
| Polarized capacitor | Common | `capacitor` | Yes | — |
| Potentiometer | Common | `potentiometer` | Yes | Wiper offsets now keep the terminal on-grid for new placements. |
| Resistor | Common | `resistor` | Yes | — |
| SPDT switch | Common | `switch_spdt` | Yes | — |
| Switch | Common | `switch` | Yes | — |
| Voltage source | Common | `voltage_source` | Yes | — |
| 555 timer | Sources | `timer_555` | Yes | Previously 8 of 8 off-grid |
| AC Voltage Source | Sources | `sine_source` | Yes | — |
| AM source | Sources | `am_source` | Yes | — |
| Analog multiplexer (2:1) | Sources | `analog_mux_2to1` | Yes | Previously 1 of 5 off-grid. The output is at the midpoint of the default five-cell width. |
| Analog multiplexer (4:1) | Sources | `analog_mux_4to1` | Yes | Previously 6 of 7 off-grid |
| Analog multiplexer (8:1) | Sources | `analog_mux_8to1` | Yes | Previously 9 of 12 off-grid |
| Analog multiplexer (16:1) | Sources | `analog_mux_16to1` | Yes | Previously 17 of 21 off-grid |
| Analog multiplexer (32:1) | Sources | `analog_mux_32to1` | Yes | Previously 31 of 38 off-grid |
| Analog multiplexer (64:1) | Sources | `analog_mux_64to1` | Yes | Previously 57 of 71 off-grid |
| Analog switch (SPDT) | Sources | `analog_switch_spdt` | Yes | Previously 3–4 of 5 off-grid |
| Analog switch (SPST) | Sources | `analog_switch_spst` | Yes | Previously 1–2 of 4 off-grid |
| CCCS | Sources | `cccs` | Yes | Previously 2 of 2 off-grid |
| CCII+ | Sources | `current_conveyor` | Yes | Previously 2 of 3 off-grid |
| CCII− | Sources | `current_conveyor` | Yes | Previously 2 of 3 off-grid |
| CCVS | Sources | `ccvs` | Yes | Previously 2 of 2 off-grid |
| Clock | Sources | `clock_source` | Yes | — |
| Comparator | Sources | `comparator` | Yes | — |
| Current source | Sources | `current_source` | Yes | — |
| Delayed buffer | Sources | `delay_buffer` | Yes | — |
| FM source | Sources | `fm_source` | Yes | — |
| Ideal op-amp | Sources | `opamp` | Yes | Previously 2 of 3 off-grid |
| Monostable | Sources | `monostable` | Yes | — |
| Noise source | Sources | `noise_source` | Yes | — |
| Norton amplifier | Sources | `norton_amp` | Yes | — |
| OTA | Sources | `ota` | Yes | — |
| Phase comparator | Sources | `phase_comparator` | Yes | Previously 2 of 3 off-grid |
| Powered op-amp | Sources | `opamp_powered` | Yes | Previously 4 of 5 off-grid |
| Pulse source | Sources | `pulse_source` | Yes | — |
| Sawtooth source | Sources | `sawtooth_source` | Yes | — |
| Schmitt trigger | Sources | `schmitt_trigger` | Yes | — |
| Square source | Sources | `square_source` | Yes | — |
| Sweep source | Sources | `sweep_source` | Yes | — |
| Triangle source | Sources | `triangle_source` | Yes | — |
| Variable rail | Sources | `variable_rail` | Yes | — |
| VCCS | Sources | `vccs` | Yes | Previously 3 of 4 off-grid |
| VCO | Sources | `vco` | Yes | Previously 5 of 6 off-grid |
| VCVS | Sources | `vcvs` | Yes | Fixed for new placements in `8ad7a51`. Verified with 1–8 inputs. Earlier layouts can still have off-grid pins. |
| Voltage rail | Sources | `voltage_rail` | Yes | — |
| DIAC | Semiconductors | `diac` | Yes | — |
| N-channel JFET | Semiconductors | `jfet` | Yes | — |
| NMOS (bulk) | Semiconductors | `mosfet_body` | Yes | — |
| NMOS power (50V/5A) | Semiconductors | `mosfet` | Yes | — |
| NMOS small (50V/200mA) | Semiconductors | `mosfet` | Yes | — |
| NPN Darlington | Semiconductors | `darlington` | Yes | — |
| P-channel JFET | Semiconductors | `jfet` | Yes | — |
| Phototransistor optocoupler | Semiconductors | `phototransistor_opto` | Yes | — |
| PMOS | Semiconductors | `mosfet` | Yes | — |
| PMOS (bulk) | Semiconductors | `mosfet_body` | Yes | — |
| PNP | Semiconductors | `bjt` | Yes | — |
| PNP Darlington | Semiconductors | `darlington` | Yes | — |
| SCR | Semiconductors | `scr` | Yes | — |
| TRIAC | Semiconductors | `triac` | Yes | — |
| Triode | Semiconductors | `triode` | Yes | — |
| Tunnel diode | Semiconductors | `tunnel_diode` | Yes | — |
| Unijunction transistor | Semiconductors | `unijunction` | Yes | — |
| Vactrol | Semiconductors | `vactrol` | Yes | — |
| Varactor | Semiconductors | `varactor` | Yes | — |
| Zener | Semiconductors | `zener` | Yes | — |
| Coupled inductors | Magnetics & lines | `transformer` | Yes | Previously 2 of 4 off-grid |
| Custom transformer | Magnetics & lines | `custom_transformer` | Yes | Previously 4 of 4 off-grid |
| Delayed SPDT relay (provisional) | Magnetics & lines | `relay_spdt` | Yes | — |
| Relay coil | Magnetics & lines | `relay_coil` | Yes | — |
| Relay contacts | Magnetics & lines | `relay_contact` | Yes | — |
| Standard SPDT relay | Magnetics & lines | `relay_spdt` | Yes | — |
| Tapped transformer | Magnetics & lines | `tapped_transformer` | Yes | Previously 3 of 5 off-grid |
| Transformer | Magnetics & lines | `transformer` | Yes | Previously 2 of 4 off-grid |
| Transmission line | Magnetics & lines | `transmission_line` | Yes | Previously 2 of 4 off-grid |
| Wire | Wire tool | `wire` | Yes | Free endpoints on the grid. An endpoint attached to an existing pin follows that pin, including off-grid pins. |
| Analog multiplexer (2:1, single-ended) | Sources | `analog_mux_2to1_single_ended` | Yes | Palette placement added. CircuitJS imports can still have off-grid pins. |
| CircuitJS OTA (five-pin) | Sources | `ota_circuitjs` | Yes | Palette placement added. CircuitJS imports can still have off-grid pins. |

All 85 rows pass for new placements. The editor uses the saved layout for existing CircuitJS imports and older native circuits so their wiring stays attached. Both formerly import-only models can also be placed in the palette with grid-aligned pins.

## Work

- [x] Align the palette components and use the same terminal coordinates for drawing, hit targets and wire endpoints.
- [ ] Verify alignment after moving, resizing, rotating or mirroring where supported. Exercise configurable pin counts, winding layouts, terminal offsets and optional pins.
- [x] Persist grid alignment for new placements. CircuitJS exports use short wires where the reference pin coordinates differ. Existing saved and imported layouts use their stored geometry.
- [ ] Update this table as each component is verified through the normal editor workflow.

## Acceptance checks

- [x] Check every palette variant at multiple anchors and verify direct wiring in the browser.
- [ ] Move and edit representative multi-pin components, then undo, redo, save and reopen. Check both pin positions and connectivity.
- [ ] Check import-only models with representative CircuitJS fixtures and verify that any geometry conversion keeps the original connections.
