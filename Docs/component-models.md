# Component models (Task 04)

Implemented: wires, ground, resistors, independent voltage/current sources, switches, capacitors, inductors, diodes, simplified BJTs, N/P JFETs, NPN/PNP Darlingtons and MOSFETs (including body diodes and a bulk-terminal variant), and a four-terminal Vactrol optocoupler (Task 10). The model registry in `engine/src/models.rs` is the single source of truth for supported kinds, terminal mapping, parameter defaults and validation rules; the solver consumes it in `engine/src/solver.rs`.

All models are idealized; they are not SPICE equivalence. Nonlinear models use the same Newton-style iteration as the diode: clamp per-step voltage changes, iterate until `|ΔV| <= convergence_tolerance_v` or `max_iterations` is hit, roll back on failure.

## Terminal mapping and conventions

Conventions: positive current flows from terminal 0 to terminal 1 (or across the junction as documented). Voltages are terminal0 minus terminal1 (where applicable). Ground is node index 0.

| Kind | Terminals (in order) | Description |
|---|---|---|
| `wire` | a, b | Merges a and b into one node |
| `ground` | gnd | Node reference for the whole circuit |
| `resistor` | a, b | `I = (Va - Vb) / R` |
| `voltage_source` | a, b | Enforces `Va - Vb = voltage_v` |
| `current_source` | a, b | Forces `I = current_a` from a to b |
| `capacitor` | a, b | Trapezoidal companion model |
| `inductor` | a, b | Trapezoidal companion model |
| `diode` | anode, cathode | Shockley model (forward-only) |
| `led` | anode, cathode | Shockley model with a current-driven display in the schematic |
| `zener` | anode, cathode | Diode with reverse breakdown approximated by a translated exponential |
| `tunnel_diode` | anode, cathode | Fixed tunnel-diode I-V curve with a negative differential-resistance region |
| `diac` | a1, a2 | Bidirectional breakover switch with hysteresis and holding-current dropout |
| `triac` | mt1, mt2, gate | Bidirectional gate-triggered latching switch with holding-current dropout |
| `varactor` | anode, cathode | Voltage-dependent junction capacitor; capacitance falls with reverse bias |
| `unijunction` | emitter, b1, b2 | Peak-triggered emitter switch with an interbase resistor and valley-current dropout |
| `triode` | grid, plate, cathode | Grid-controlled Child-Langmuir plate current with cutoff |
| `switch` | a, b | Ideal switch: closed = small resistance, open = no connection |
| `bjt` | base, collector, emitter | Simplified two-junction Ebers–Moll BJT |
| `jfet` | gate, source, drain | Depletion JFET, polarity selected by `p_channel` |
| `darlington` | base, collector, emitter | Effective composite-gain, two-junction BE Darlington approximation |
| `scr` | anode, cathode, gate | Gate-triggered latching rectifier with anode holding-current dropout |
| `mosfet` | gate, source, drain | Simplified square-law MOSFET; optional body diodes tied to source (NMOS) or drain (PMOS) |
| `mosfet_body` | gate, source, drain, body | Simplified MOSFET with an explicit bulk terminal and body diodes |
| `vactrol` | led_anode, led_cathode, cell_a, cell_b | Resistive optocoupler: LED drives an isolated first-order conductance cell |

## Parameter defaults and validation

| Kind | Parameter | Default | Validation |
|---|---|---|---|
| `resistor` | `resistance_ohm` | 1000.0 | positive |
| `voltage_source` | `voltage_v` | 5.0 | finite |
| `current_source` | `current_a` | 1e-3 | finite |
| `capacitor` | `capacitance_f` | 1e-6 | positive |
| `capacitor` | `initial_voltage_v` | 0.0 | finite |
| `capacitor` | `series_resistance_ohm` | 0.0 | non-negative |
| `capacitor` | `polarized` | 0.0 | binary (0/1) |
| `capacitor` | `max_reverse_voltage_v` | 1.0 | non-negative |
| `inductor` | `inductance_h` | 1e-3 | positive |
| `diode` | `is_a` | 1e-12 | positive |
| `diode` | `emission` | 1.0 | positive |
| `diode` | `breakdown_v` | 0.0 | non-negative; 0 disables reverse breakdown |
| `diode` | `series_resistance_ohm` | 0.0 | non-negative |
| `led` | `is_a` | 93.2e-12 | positive |
| `led` | `emission` | 3.73 | positive |
| `led` | `breakdown_v` | 0.0 | non-negative; 0 disables reverse breakdown |
| `led` | `series_resistance_ohm` | 0.0 | non-negative |
| `led` | `color_r`, `color_g`, `color_b` | 1.0, 0.0, 0.0 | each in [0, 1] |
| `led` | `max_brightness_current_a` | 0.01 | positive |
| `zener` | `is_a` | 1.7143528192808883e-7 | positive |
| `zener` | `emission` | 2.0 | positive |
| `zener` | `breakdown_v` | 5.6 | positive |
| `zener` | `series_resistance_ohm` | 0.0 | non-negative |
| `switch` | `closed` | 1.0 | binary (0 or 1) |
| `switch` | `resistance_ohm` | 1e-3 | positive (used when closed) |
| `bjt` | `beta` | 100.0 | positive (used to derive forward and reverse transport factors) |
| `bjt` | `is_a` | 1e-12 | positive (shared base-emitter/base-collector junction scale) |
| `bjt` | `emission` | 1.0 | positive (shared junction emission coefficient) |
| `bjt` | `pnp` | 0.0 | binary (0 = NPN, 1 = PNP) |
| `jfet` | `idss_a` | 0.01 | positive, at most 1e6 A |
| `jfet` | `pinch_off_v` | 4.0 | [1e-6, 1e6] V |
| `jfet` | `p_channel` | 0.0 | binary (0 = N-channel, 1 = P-channel) |
| `darlington` | `beta` | 10000.0 | positive, at most 1e9 |
| `darlington` | `is_a` | 1e-12 | positive, at most 1e-3 A |
| `darlington` | `emission` | 1.0 | [1e-3, 100] |
| `darlington` | `pnp` | 0.0 | binary (0 = NPN, 1 = PNP) |
| `scr` | `gate_trigger_current_a` | 1e-3 | positive; at most 1e3 A |
| `scr` | `gate_forward_voltage_v` | 0.6 | positive; at most 100 V |
| `scr` | `gate_resistance_ohm` | 100.0 | [1e-6, 1e9] ohm |
| `scr` | `holding_current_a` | 5e-3 | positive; at most 1e6 A |
| `scr` | `on_voltage_v` | 1.0 | positive; at most 1e3 V |
| `scr` | `on_resistance_ohm` | 1.0 | [1e-6, 1e9] ohm |
| `scr` | `off_conductance_s` | 1e-9 | positive; at most 1e3 S |
| `mosfet` | `pnp` | 0.0 | binary (0 = NMOS, 1 = PMOS) |
| `mosfet` | `vt` | 1.5 | finite |
| `mosfet` | `beta` | 0.02 | positive |
| `mosfet` | `body_diode` | 0.0 | binary (0 = off, 1 = on) |
| `mosfet_body` | `body_diode` | 1.0 | binary (0 = off, 1 = on) |
| `vactrol` | `dark_resistance_ohm` | 10e6 | positive |
| `vactrol` | `resistance_at_1ma_ohm` | 30e3 | positive |
| `vactrol` | `response_exponent` | 0.8 | positive |
| `vactrol` | `minimum_resistance_ohm` | 1.5e3 | positive |
| `vactrol` | `turn_on_s` | 2.5e-3 | positive |
| `vactrol` | `turn_off_s` | 8.403422185645153e-3 | positive |

Unsupported kinds are rejected at `add` time with `invalid_value` / `kind`. Unsupported parameter keys are accepted by `set_parameter` (existing contract) but have no effect.

## Per-model behavior

### `switch`
Closed: stamps `G = 1 / resistance_ohm` (default 1e-3 ohm). Open: no stamp (no connection). Current measurement: `(Va - Vb) / R` when closed, else 0. Toggling via `set_parameter("closed", 0.0 | 1.0)`; only binary values are accepted.

### `capacitor`
Uses a trapezoidal companion model. `series_resistance_ohm` adds a series ESR while `voltage` continues to report the external terminal voltage; `initial_voltage_v` configures the initial dielectric voltage. Zero ESR preserves the ideal-capacitor model. `polarized = 1` marks terminal `a` as the positive plate and draws a `+` marker; when the reverse voltage exceeds `max_reverse_voltage_v`, the solver records a non-stopping `rating_exceeded` diagnostic (the reference stops the simulation, which Electrow does not). Polarity and its rating are configured document parameters, so they survive reset and save/reopen. Importers retain configured initial voltage, ESR, polarity and reverse-voltage rating, but do not import a saved transient voltage.

### `diode`, `led` and `zener`

Diodes, LEDs and Zeners use an implicit Shockley branch with optional non-negative `series_resistance_ohm` and `breakdown_v`. The solver solves for junction voltage and stamps the differential conductance transformed through the series resistance. Zero resistance and zero breakdown preserve the ideal Shockley branch. Named diode presets include CircuitJS saturation current, emission coefficient, series resistance and breakdown voltage for 1N5711, 1N5712, BAT85, 1N4004 and 1N4148; these remain approximate compact models, not vendor SPICE models.

### `tunnel_diode`

Uses a fixed two-terminal curve with peak current near 0.1 V and a falling-current region through the valley near 0.37 V. With `Vp = 0.1 V`, `Ip = 4.7 mA`, `Vv = 0.37 V`, `Vt = 0.026 V`, `Vpp = 0.525 V`, and `Iv = 370 µA`:

```
I = Ip * exp(-Vpp/Vt) * (exp(V/Vt) - 1)
  + Ip * (V/Vp) * exp(1 - V/Vp)
  + Iv * exp(V - Vv) - Iv * exp(-Vv)
```

The analytic derivative is stamped into the nonlinear solve. Exponents are clamped to `[-100, 50]`, conductance and current are bounded, and per-iteration voltage limiting is shared with the diode family. This fixed compact model has no user-editable device parameters, temperature behavior or junction capacitance. Falstad type `175` and XML `<TunnelDiode>` records round-trip without saved transient state.

### `diac` (simplified bidirectional trigger diode)

The two terminals are `a1` and `a2`. The unlatched device blocks in either direction with `off_conductance_s` leakage until `|Va1 - Va2|` reaches `breakover_voltage_v`. It then latches in that polarity and uses the finite branch `I = sign(V) * (|V| - on_voltage_v) / on_resistance_ohm`. The latch resets when conducting current falls below `holding_current_a`. Each DIAC may change state once per accepted step; state is staged with the nonlinear solve, and reset/load clears it. DC operating-point analysis does not trigger the latch.

This threshold model captures symmetric breakover, switching into the conducting region and holding-current dropout. It omits breakover spread, dynamic resistance changes, capacitance, temperature, turn-on delay and device-specific behavior. Positive and negative breakover operating regions are covered by `19-diac-positive-breakover.json` and `19-diac-negative-breakover.json`.

### `triac` (simplified bidirectional thyristor)

Terminal order is MT1, MT2, gate. A piecewise-linear bidirectional gate branch references MT1; a gate-current magnitude at or above `gate_trigger_current_a` triggers the main branch in either MT2 polarity when the available main current reaches `holding_current_a`. The conducting branch uses `on_voltage_v` and `on_resistance_ohm`, with current polarity following MT2 relative to MT1. The latch remains after gate current is removed and clears when main current drops below the holding threshold. State changes are staged with the nonlinear solve and committed only for accepted steps. Reset/load clears the latch; DC operating-point analysis does not trigger it.

This reduced model treats the four gate quadrants symmetrically and omits quadrant-dependent trigger thresholds, commutation, turn-off time, snubber behavior, reverse breakdown and device-specific effects. `19-triac-positive-trigger.json` and `19-triac-negative-trigger.json` cover both main-terminal polarities.

### `varactor` (depletion junction capacitance)

For reverse voltage `V = Vanode - Vcathode <= 0`, the depletion capacitance is `C(V) = C0 * (1 - V/Vj)^(-m)`, where `C0` is `capacitance_f`, `Vj` is `junction_voltage_v`, and `m` is `grading_coefficient`. Its integrated charge is used in the trapezoidal companion model, so capacitance and charge remain consistent as the reverse bias changes. At non-reverse bias, capacitance is held at `C0`; this model omits forward Shockley conduction and is intended for reverse-biased tuning circuits. DC analysis treats it as an open circuit.

`19-varactor-reverse-1v.json` and `19-varactor-reverse-5v.json` verify that stored charge grows more slowly per volt at higher reverse bias; a derivative check validates the analytic capacitance against the charge curve.

### `unijunction` (simplified peak-triggered device)

Terminal order is emitter, base 1 and base 2. A fixed interbase resistor connects B2 to B1. The emitter branch remains at its finite off conductance until `Ve - Vb1 >= intrinsic_standoff_ratio * (Vb2 - Vb1) + peak_voltage_offset_v` and the prospective branch current can exceed `valley_current_a`. It then latches into a finite valley branch, `Ie = (Ve - Vb1 - valley_voltage_v) / on_resistance_ohm`, and unlatches below the valley current. State changes are accepted-step-only and reset/load clears the latch. This simplified unijunction model omits device spread, dynamic negative-resistance curves, temperature, capacitance and frequency behavior. `19-unijunction-blocking.json` and `19-unijunction-valley.json` establish the blocking and valley regions.

### `triode` (simplified vacuum tube)

With `Vpk = Vplate - Vcathode` and `Vgk = Vgrid - Vcathode`, the plate current is `Ip = K * max(Vpk + μ * Vgk, 0)^(3/2)`, where `amplification_factor` is `μ` and `perveance_a_per_v_3_2` is `K`. The analytic partial conductances with respect to plate and grid voltage are stamped as a controlled current source. Negative effective voltage is cutoff. Grid current is not modeled, so the grid is ideal and may be driven positive without drawing current. The operating-region fixtures `19-triode-cutoff.json` and `19-triode-conduction.json` establish cutoff and grid-controlled conduction.

This Child-Langmuir approximation omits grid current, screen grids, contact potential, nonlinear Koren curves, capacitance, temperature, noise and device-specific ratings; it is suitable for qualitative bias and operating-region studies only.

### `bjt` (simplified two-junction Ebers–Moll)
`pnp` sets polarity `pn = +1` for NPN and `-1` for PNP. The two forward-oriented junction voltages are `vbe = pn * (Vb - Ve)` and `vbc = pn * (Vb - Vc)`. Both use `I(v) = is_a * (exp(clamp(v / Vt, -100, 50)) - 1)`, with `Vt = emission * 0.025865`; their differential conductances are the corresponding limited exponential derivative. `Ibe` and `Ibc` denote those transformed-polarity junction currents. The shared `is_a` is a backward-compatible approximation for both junction saturation currents.

The transport factors are both `alpha = beta / (beta + 1)`. Terminal currents, positive when leaving the respective physical terminal, are:

```
Ib = pn * (1 - alpha) * (Ibe + Ibc)
Ic = pn * (alpha * Ibe - Ibc)
Ie = pn * (-Ibe + alpha * Ibc)
```

These currents sum to zero. With both junctions reverse-biased the collector-base junction contributes finite reverse leakage (cutoff); with forward BE bias and reverse BC bias the collector current is approximately `beta * Ib` (forward-active); with both junctions forward-biased the BC current counteracts collector current, naturally clamping it in saturation. Each junction is linearized and stamped into the shared Newton solve. The per-step junction-voltage limiter and finite exponent clamp bound updates. `current` reports polarity-normalized `alpha * Ibe - Ibc`, so equivalent NPN/PNP operation has the same positive reading. `voltage` remains `Vc - Ve`.

Optional `avalanche_be_v` and `avalanche_bc_v` parameters enable reverse-junction soft-knee breakdown, anchored at `avalanche_current_a` with width `avalanche_knee_v`; both breakdown thresholds default to zero (disabled). A configured B-E avalanche can add seeded uniform equivalent-voltage noise (`avalanche_noise_v`, `avalanche_noise_seed`) only while reverse B-E voltage is at or above breakdown. In an open-base-like condition where B-C is forward biased, the B-E branch has a hysteretic snapback approximation: it strikes at `V(BR)EBO + 1.6 V`, sustains at `V(BR)EBO + 0.4 V`, and drops out below 1 mA. These fixed offsets are behavioral defaults, not device-specific ratings.

Limitations: no Early effect, junction capacitance, series resistance or temperature model; avalanche snapback parameters cannot yet be imported from or exported to Falstad model cards; forward and reverse gains are assumed equal, and both junctions share the same `is_a` and `emission`. This is not a vendor or SPICE model.

Falstad type `32` and XML `<tm>` custom BJT definitions map `IS` to `is_a` and `NF` to `emission`. These fields are editable and round-trip through native documents and both reference exporters. The simplified Electrow model cannot reproduce model flags, leakage currents, reverse emission/gain, Early effect or other transistor-card parameters; the importer reports those omissions.

### `jfet` (depletion-mode Shockley model)

Terminal order is gate, source, drain. `p_channel = 0` selects N-channel and `1` selects P-channel. For calculation, voltages are polarity-normalized (`pn = +1` for N, `-1` for P), and source/drain are exchanged if necessary so the normalized drain-source voltage is non-negative. The normalized gate-source voltage is limited to `[-pinch_off_v, 0]`; forward gate drive does not model a gate junction.

Let `Vp = pinch_off_v`, `VGS` be the normalized gate-source voltage, `VDS >= 0` the normalized drain-source voltage, and `VDS,sat = max(Vp + VGS, 0)`. In the conducting linear region:

```
ID = IDSS * (2 * (1 + VGS/Vp) * VDS/Vp - (VDS/Vp)^2)
```

In saturation, `ID = IDSS * (1 + VGS/Vp)^2`, with a small `1e-8 S` output conductance beyond the knee. At cutoff (`VGS <= -Vp`), the same small conductance bounds the off-state. Thus `IDSS` is the nominal saturation current at `VGS = 0`, not a guaranteed value when the external load forces the device into its linear region. N/P polarity mirrors are equivalent; the `current` measurement reports positive normalized channel current while `voltage` reports physical `Vdrain - Vsource`.

The solver uses the analytic piecewise derivatives in Newton stamps, limits terminal voltage updates to 0.5 V per iteration, bounds internal terminal voltages and constrains model parameter ranges to keep numerical values finite. Limitations: no gate-junction current or breakdown, channel-length modulation beyond the small fixed output conductance, capacitances, noise, temperature behavior, vendor catalogs or additional JFET variants.

### `darlington` (effective composite BJT)

Three terminals are base, collector, emitter. `pnp` selects NPN/PNP. The model retains the BJT two-junction Ebers–Moll transport stamping and polarity behavior, with the configured `beta` interpreted as effective composite gain. The base-emitter branch uses twice the configured emission thermal voltage (`2 * emission * 0.025865 V`) to represent two series BE junction drops; the base-collector branch remains a single junction. Defaults are `beta = 10000`, `is_a = 1e-12 A`, and `emission = 1`. Exponents are clamped to the same finite range as `bjt`; `beta`, `is_a` and `emission` are range-limited to keep linearized stamps finite (`beta <= 1e9`, `is_a <= 1e-3 A`, `1e-3 <= emission <= 100`).

This is a three-terminal effective approximation, not an internally resolved pair of BJTs: it has no hidden intermediate base node, separate transistor gains/saturation currents, unequal component temperatures, storage time or parasitics. It is intentionally a separate kind from `bjt`; legacy `bjt` documents and their defaults are not reinterpreted.

### `scr` (simplified silicon-controlled rectifier)

The terminal order is anode, cathode, gate. The default unlatched model blocks forward anode current apart from the finite `off_conductance_s` leakage. The gate-cathode junction is piecewise linear: below `gate_forward_voltage_v` its leakage uses that same small conductance; above the knee its current is `(Vgate - Vcathode - gate_forward_voltage_v) / gate_resistance_ohm`. A gate current at or above `gate_trigger_current_a` triggers the SCR only when the anode is forward biased and the resulting on-branch current reaches `holding_current_a`; a gate pulse alone cannot latch it below holding current.

The on-state is a finite piecewise-linear branch: for `Vak > on_voltage_v`, anode current is `(Vak - on_voltage_v) / on_resistance_ohm`; otherwise the off-state leakage applies. Once triggered, the solver retains the latch until that anode current is below `holding_current_a`. Each SCR may change latch state at most once per accepted time step, preventing Newton iterations from repeatedly toggling it. The latch is staged with the solver's working state and committed only after the step converges; rejected attempts cannot alter it. DC operating-point solves do not trigger or reset it. Reset/load starts unlatched, so repeating the same input sequence is deterministic.

The solver clamps SCR terminal differences to ±1e6 V and limits each SCR voltage update using the diode-step limiter. Positive resistance bounds prevent unbounded on/gate conductance, and the finite off conductance bounds the blocking state. This is a numerical threshold model, not an SCR vendor model: it omits turn-on delay, reverse-breakdown behavior, temperature, commutation physics, dynamic resistance changes and holding-current behavior during an individual timestep. Falstad type `177` imports and exports the supported trigger-current, holding-current and gate-resistance fields; saved voltages are warned and ignored. Darlington type `400` remains unsupported because its composite dump contains nested element records.

### `mosfet` and `mosfet_body` (simplified)
Falstad-style square-law model. Terminal order is gate, source, drain, followed by body for `mosfet_body`. For the three-terminal kind, body is tied internally to source for NMOS and drain for PMOS. Body diodes are disabled by default on `mosfet` to preserve existing documents; `mosfet_body` defaults to enabled. `body_diode` can explicitly enable or disable them on either kind.

Nodes may be swapped automatically (Falstad convention): when the algebraically closer terminal would swap, source and drain are exchanged before computing `vgs = Vg - Vs` and `vds = Vd - Vs`. `pn = +1` for NMOS, `-1` for PMOS; source/drain are selected by comparing `pn * vs[source_initial]` vs `pn * vs[drain_initial]`.

- Cutoff (`vgs < vt`): `Gds = 1e-8`, `ids = vds * Gds`
- Linear (`vds < vgs - vt`): `ids = beta * ((vgs - vt) * vds - vds^2 / 2)`, `gm = beta * vds`, `Gds = beta * (vgs - vds - vt)`
- Saturation (`vds >= vgs - vt`): `gm = beta * (vgs - vt)`, `ids = 0.5 * beta * (vgs - vt)^2 + (vds - (vgs - vt)) * 1e-8`

Nonlinear iteration clamps source/drain voltage changes to ±0.5 V per step; convergence is checked against 10 mV (scaled by 100 when `beta > 1`, matching Falstad's stricter threshold). Gate voltage is not clamped. `current` measurement: `ids` (after source/drain swap). `voltage` measurement: `Vd - Vs` (physical drain-source).

Body diodes use a Shockley model with `Is = 1.7143528192808883e-7 A` and emission coefficient 2.0. The explicit body terminal is post 3 and controls both diode connections; the three-terminal form ties it as described above.

Limits: no body effect, `rds` model, avalanche/gilbert/trap effects, or gate capacitances.

XML `<mm>` model definitions map `vt`, `be`, simulated body-diode behavior and an explicit bulk terminal to these element properties. Nonzero channel-length modulation and gate capacitances, digital/display options and unsupported model flags are reported. Export preserves the supported values as legacy per-element XML parameters; the model name and unsupported card fields are not retained. Custom MOSFET model cards in Falstad text remain unsupported because CircuitJS does not emit a corresponding text model record.

### `vactrol` (Task 10)

Behavioral reimplementation of the Vactrol fork's documented transfer model (see [fork-features.md](fork-features.md)); no Java source was copied. The LED uses a fixed Shockley model (`Is = 3.203535273232067e-9`, emission `4.077`, `Vt = 0.025865`, exponent clamped to 50). For LED current `I > 0`:

`Rtarget = clamp(30 kΩ * (I/1 mA)^-0.8, 1.5 kΩ, 10 MΩ)`, with the parameters above; `I <= 0` gives the dark resistance. Cell conductance is advanced with the exact first-order solution `G += (Gtarget - G) * (1 - exp(-dt/tau))`, where `tau` is `turn_on_s` when rising and `turn_off_s` when falling. This is stable when the timestep grows. LED reverse breakdown (3 V), avalanche and noise are not implemented. `current` measurement is the cell current; `voltage` is the LED voltage.

## Tests

Regression tests live in `engine/src/solver.rs` and `engine/src/models.rs`.

- `switch_conducts_only_when_closed`: open switch blocks current (0 V across resistor); closed switch conducts with `R = 1e-3`.
- `switch_toggle_rejects_invalid_binary_value`: `closed = 0.5` rejected.
- `bjt_cutoff_has_only_reverse_junction_leakage`: grounded base/emitter and reverse-biased collector-base junction produce only pA-scale leakage.
- `diode_series_resistance_reduces_current_and_counts_in_terminal_voltage`: verifies the series-resistance branch lowers current and contributes to the external diode voltage.
- `bjt_converges_and_scales_with_beta`: NPN in forward-active operation; measured collector/base current gain is approximately the configured beta.
- `bjt_saturation_clamps_collector_to_base_emitter_region`: overdriven NPN collector is clamped below the base, and collector current agrees with the collector load.
- `bjt_pnp_is_the_polarity_mirror_of_npn`: mirrored NPN/PNP bias points and polarity-normalized collector currents agree.
- `jfet_reaches_idss_at_zero_gate_bias_and_pinches_off`: saturation current at zero gate bias and depletion cutoff are checked numerically.
- `jfet_p_channel_is_the_voltage_polarity_mirror`: complementary channel operation produces mirrored terminal voltages and equal normalized current.
- `darlington_has_composite_gain_and_two_junction_be_drop`: verifies gain and a base-emitter voltage above a single-junction BJT operating point.
- `darlington_saturation_clamps_collector_and_remains_finite`: verifies collector clamping under overdrive.
- `scr_blocks_forward_current_without_gate_drive`, `scr_gate_trigger_picks_up_and_latches_after_gate_is_removed`, `scr_does_not_latch_when_gate_trigger_cannot_reach_holding_current`, and `scr_drops_out_below_holding_current`: cover blocking, pickup/latching and holding-current dropout.
- `scr_reset_clears_latch_and_repeats_trigger_deterministically` and `scr_rejected_attempt_does_not_commit_latch`: ensure reset reproducibility and accepted-step-only state commits.
- `bjt_switching_fixture`: legacy active-region fixture (`tests/fixtures/06-bjt-switching.json`) remains valid.
- `mosfet_linear_region_matches_analytic_ids`: NMOS in linear region (VGS = 5 V, VDS = 3 V, vt = 1.5, beta = 0.02); `ids` matches the analytic `beta * ((vgs - vt) * vds - vds^2 / 2)` within 5 mA.
- `mosfet_body_diode_clamps_nmos_and_pmos_loads`: both polarities forward-bias the correctly oriented body diode.
- `mosfet_body_terminal_controls_diode_mapping`: an explicit grounded body prevents the implicit source-tied NMOS diode path.
- `vactrol_transfer_matches_documented_checkpoints`: 0/1/10/40 mA map to 10 MΩ / 30 kΩ / ~4.75 kΩ / ~1.57 kΩ, with min/max clamps.
- `vactrol_conductance_update_is_exact_and_bounded`: exact first-order step and no overshoot for large timesteps.
- `vactrol_fixture`: driven LED pulls down a 10 kΩ load after 10 ms (`tests/fixtures/10-vactrol.json`).
- `unsupported_kind_is_rejected_at_add_time`: unknown kinds are rejected by `apply_operations`.
- `models::tests::registry_covers_supported_kinds`: the registry lists every supported kind.

JFET, Darlington and SCR placement, named terminal labels and properties controls are provided through the registry-backed browser editor. Legacy JFET text (`j`) and XML (`<j>`) records map their `vt`/`beta` pair to pinch-off magnitude and `IDSS = beta * |vt|² / 2`; channel polarity comes from flag bit 0. Hand-authored fixtures exercise this mapping in both formats, based on the record layout in the checked-out CircuitJS `tests/jfet1.txt`. Named/custom JFET model definitions remain unsupported. Custom diode records (`34` and `<dm>`) map saturation current, series resistance, emission coefficient and breakdown voltage to editable native parameters; Falstad `f` and `fi` are UI metadata and produce warnings when nonzero. LED color and maximum-brightness current also round-trip through reference formats. Falstad SCR type `177` imports and exports trigger current, holding current and gate resistance from the checked-out `SCRElm.dump()` layout; saved voltages produce an explicit warning because transient state is not persisted. The exporter skips SCRs whose branch parameters cannot be represented in that format. Darlington type `400` remains unsupported because the reference `CompositeElm.dump()` embeds nested element records that the importer does not yet decode. Unsupported records are reported as `unsupported_record`; they are not substituted with `bjt`, `mosfet` or another model.

## Open questions / deferred

- Controlled sources (VCCS/CCCS), op-amps, digital gates: not in this slice; deferred pending demand.
- MOSFET body effect, `rds`, avalanche, trapping and gate capacitances are not implemented.
- BJT Early effect and junction capacitance: not implemented.
- Saturation-limited transconductance / gate capacitances: not implemented.
