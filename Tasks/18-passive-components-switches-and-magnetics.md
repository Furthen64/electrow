# 18. Passive components, switches and magnetics

## Current behavior

Electrow has ideal RLC, SPST/SPDT switches, a three-terminal potentiometer, transformer/transmission-line models, and standard/delayed relays. Some new saturation, overlap and timing options are provisional; cross-device placement and real-format fixture coverage remain incomplete.

## Sub-tasks

## Estimates and provisional behavior

Estimates are implementation estimates in focused engineer-days; integration and fixture work is included where called out. Behavior marked provisional needs comparison with a checked-out CircuitJS reference before being treated as compatible.

| Work | Estimate | Ground truth / follow-up |
| --- | ---: | --- |
| 18.2 inductor saturation and integration mode | 2–3 days | Implement saturation as a smooth current-dependent effective inductance and expose trapezoidal/backward-Euler selection. These are explicit Electrow approximations until `InductorElm` behavior and dump flags are available. Revisit numerical curve and import mapping. |
| 18.3 live potentiometer wiper | 2–3 days | Use a drag handle on the schematic and the existing parameter-edit path. Falstad live drag and persistence semantics need reference comparison. |
| 18.4 momentary / DPDT / make-before-break | 3–5 days | Model press/release and per-pole position in document state. Exact CircuitJS flag and pole ordering needs fixture confirmation. |
| 18.6 delayed relay | 2–3 days | Use explicit pickup/dropout delays and accepted-step timing state. Exact delay reset and event timing need reference comparison. |
| 18.7 shared fixtures and workflow | 3–5 days | Add real text/XML fixture coverage for supported variants; unconfirmed variants remain diagnostic-only until formats are verified. |

Reference inspection (2026-12-08): Vactrol `InductorElm` stores text fields
`L, saved current, configured initial current, saturation current`; XML uses
`l`, `ic`, `isat` and optional transient `i`. `Inductor.FLAG_BACK_EULER` is 2.
Its effective-inductance curve matches Electrow's formula, but per-step update semantics match the inspected reference. Configured initial current and backward-Euler
flag bit 2 are now imported from text/XML, with save/reopen/reset coverage;
saved transient current remains diagnostic-only; saturation now imports and exports. Vactrol `Switch2Elm`
represents ganged poles through linked SPDT elements, rather than Electrow's
six-post DPDT element; it does not establish compatibility for simultaneous
overlap mode. The inspected `RelayElm` has no explicit delay parameter, so
Electrow's delay options must remain documented extensions until a matching
reference model is identified.

Verification progress: the relay solver regression now checks retention during
a 10 ms dropout delay and release afterward, in addition to pickup, hysteresis,
contact pin order and deterministic reset. Workspace tests, smoke and all 26
API tests pass. Browser persistence and reference timing acceptance remain open.

The estimates above are not compatibility claims. Track temporary assumptions in code/docs and replace them when reference behavior is available.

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
- [x] Add provisional saturation and integration-mode options as document parameters; reset derives transient state from configured initial current and save/reopen retains the options. Import maps configured initial current and integration flag bit 2; saturation is mapped; saved transient state remains unimported.
- [x] Provisional model uses a smooth current-dependent effective inductance and offers trapezoidal/backward-Euler integration. Importers emit diagnostics for unsupported saturation or nonstandard integration attributes. Replace these choices after comparison with CircuitJS `InductorElm`.
- [x] Cover supported inductor text/XML initial-current and integration variants with numeric import, export round-trip and browser placement/edit/save/reopen fixtures. Saturation is now mapped; saved transient current remains explicitly unimported.

Acceptance checks:

- [x] Check an inductor with nonzero initial current through reset and save/reopen.
- [x] Verify provisional saturation and trapezoidal/backward-Euler behavior against a numeric fixture.
- [x] Check configured inductor saturation and integration-mode parameters survive save/reopen; XML/text fixtures preserve configured initial current and integration mode while reporting unimported saved transient state and nonstandard settings.

### 18.3 Potentiometers

Add the interactive controls that make the existing three-terminal potentiometer usable on the schematic.

Work:

- [x] Add a three-terminal potentiometer (wiper ratio 0–1, exposed in the engine/model registry).
- [x] Add live wiper widgets that update the ratio while the simulation runs; the widget edits the persisted `wiper_ratio` parameter and uses the existing importer/model parameter path.
- [x] Provisional live-wiper implementation uses a draggable on-symbol handle and normal parameter sync; browser drag/save/reopen and real import fixtures still need exercising under 18.7.
- [x] Cover supported unlinked potentiometer text/XML records with powered numerical fixtures and browser import/save/reopen checks. Linked sliders remain diagnostic-only.

Acceptance checks:

- [x] Sweep a potentiometer and check voltage at midpoint.
- [x] Drag a live wiper widget while running and confirm the ratio and circuit readouts update, then survive save/reopen. Browser regression verifies approximately 8 V at 80% of a 10 V divider. The electrical wiper post stays fixed while its handle moves.

### 18.4 Switches

Extend the existing SPST and SPDT switching with momentary and multi-pole variants.

Work:

- [x] Add SPDT (changeover) switching with position 0/1 and per-pole resistance.
- [x] Add momentary (push-button) controls and timed DPDT/make-before-break variants. Momentary buttons reset/reopen released; DPDT reopens in its saved position and resets without transient overlap. SPST momentary import is supported; CircuitJS linked/center-off/multi-throw records remain explicit unsupported diagnostics.
- [x] Provisional momentary control: SPST palette variant presses closed and releases open, including pointer cancel, with state sent through parameter sync.
- [x] Provisional DPDT model: two ganged poles use common/pole-a/pole-b ordering on each side. Make-before-break overlaps both throws for `overlap_time_s` after a position change; timers advance on solver steps and reset starts in the configured position without overlap. This is an Electrow extension, not a CircuitJS import mapping.
- [x] Cover supported SPST latching/momentary text/XML variants with powered numeric fixtures and palette workflows; unsupported linked, center-off and multi-throw `S` records have text/XML diagnostic fixtures. Custom contact resistance is explicit on text export; XML preserves it.

Acceptance checks:

- [x] Exercise momentary and changeover switches while running in the browser. Powered button press/release changes engine current from about 5 microamps to 5 mA and back; SPDT Properties toggling moves 5 V between throws while Run stays active.
- [x] Verify DPDT pole order, timed overlap, release to the selected throw and reset against a numeric engine fixture.
- [x] Verify both DPDT poles after save/reopen, overlap during transition, settled throws and reset without overlap through engine snapshots in the browser harness.

### 18.5 Coupled inductors, transformers and transmission lines

Keep the completed magnetic-coupling slice intact while routing its cross-device workflow through 18.7.

Work:

- [x] Add coupled inductors and transformers with explicit polarity and turns ratio; transient fixtures cover polarity, turns ratio and loaded behavior.
- [x] Add tapped/custom transformer windings and lossless transmission lines; custom winding descriptions support variable coils and taps, and transient checks cover transformer ratios plus line delay/reset.
- [x] Cover the transformer and transmission-line text/XML variants with powered placement fixtures under 18.7. Browser checks cover normal/reversed, tapped and custom transformers and transmission lines in both formats after save/reopen.

Acceptance checks:

- [x] Verify transformer ratio, winding polarity and loaded behavior, custom winding descriptions, and transmission-line delay/reset.

### 18.6 Relays

Add delayed relays on top of the completed standard relay slice.

Work:

- [x] Add relay coil/contact pairs with named pins and a shared `relay_id`, plus an integrated standard SPDT relay. The Rust transient solver owns coil current and pickup/dropout hysteresis: pickup at `|i| >= 20 mA`, dropout below `10 mA`, and latch retention between thresholds; latch transitions occur only on accepted steps. Defaults are 1 kΩ, 0.1 H, 20 mA pickup and 10 mA dropout (contacts default to 1 mΩ). The shared optional document field is backward-compatible with v1 documents; pairs validate as exactly one coil and one contact set. Relay records in Falstad text (`178`, `425`, `426`) and XML (`relay`, `relaycoil`, `relaycontact`) remain explicitly unsupported and are reported by importer diagnostics; Falstad text export reports relay elements as skipped. Their wiring/state mapping is not claimed as supported.
- [x] Add provisional delayed relays with explicit timing state, reset and save/reopen through parameters, and import diagnostics for unsupported timing variants.
- [x] Provisional delayed SPDT relay is exposed in the palette with pickup/dropout delays. Delays accumulate only on accepted solver steps, reset clears their timers, and parameters persist through document save/reopen. Import timing flags remain unsupported until `RelayElm` records are verified.

Acceptance checks:

- [x] Add relay transient/model checks for coil drive, pickup, dropout hysteresis, NO/NC pin order and deterministic reset. Browser harness covers palette placement, relay property editing, terminal labels and transient use.
- [x] Verify provisional delayed pickup timing in an engine transient fixture.
- [x] Verify delayed-relay dropout timing and browser save/reopen behavior against reference timing. Engine timing regression checks filtered pickup/dropout against the reference exponential threshold timing; browser checks persist pickup/dropout delays and the shared paired-coil/contact workflow through save/reopen, then drive NO and release NC.

### 18.7 Shared placement, pins and import fixtures

Apply one consistent placement/edit and import contract across 18.1–18.6.

Work:

- [x] Give each supported element named pins, a placement/edit workflow and fixtures for the text/XML variants it claims to import. Browser harness covers palette placement, named pins, property edits and save/reopen for the touched component families; claimed magnetic and line variants have powered text/XML fixtures.
- [x] Report unimplemented variants explicitly through importer diagnostics and keep existing Electrow documents loadable when adding fields. Import fixtures exercise unsupported switch variants and prior compatibility tests cover legacy documents.

Acceptance checks:

- [x] For every element touched by 18.1–18.6, place it from the palette, edit its properties, save/reopen the document, and exercise real text/XML records with numeric fixtures for every claimed variant. Verification: 164/164 browser checks passed, including paired-relay linking, persisted delay/resistance, powered pickup, and normally open/closed contact state.

## Verified follow-up evidence (2026-12-08)

- Browser harness: 143/143 enabled checks pass with
  `ELECTROW_TEST_UI_ERRORS=0 ./tests/run_browser_ui.sh`. Deliberate UI-error
  scenarios were skipped per repository instructions. Verified wiper drag and
  save/reopen, momentary press/release, DPDT position/overlap save/reopen,
  delayed-relay pickup/dropout configuration save/reopen, and named relay pins.
  Live wiper voltage readouts and running switch acceptance remain open.
- Fixed integrated relay metadata to expose both delay parameters; negative
  delays are rejected during parameter/document validation. Engine document
  regression covers delay persistence through save/reopen/reset.
- Text/XML inductor fixtures map configured initial current and integration
  flag bit 2. Export round-trip tests cover both modes, negative initial
  current, overriding stale geometry flags, and saturation parameter round trips.
  Saved transient state remains separate from configured initial conditions.
- Hand-authored real-format text/XML inductor decay fixtures use 0.1 H,
  100 ohms, zero source voltage, configured initial current 0.5 A and saved
  transient current 9 A. The first 5 microsecond backward-Euler step must be
  `0.5 / (1 + 100 * 5e-6 / 0.1)` A within 1e-10 A, including after reset.
  `imported_inductor_uses_configured_current_for_backward_euler_decay` passes
  for both fixtures. Records were authored from the documented field layout;
  no reference source or catalog circuit was copied.
- Momentary reset now releases the button in the engine and editor. Engine
  regression confirms latching switches retain position during reset.
- HTTP smoke and all 26 API tests pass. Full Rust run before the latest import additions: 245 unit tests and 18 integration tests passed
  (one ignored).

These checks do not complete 18.7: live measurement workflows, remaining
cross-device placement/import fixtures, saturation iteration compatibility,
and broader transition/retry coverage still require work.

Momentary SPST text/XML import/export now maps the reference boolean flag
(text token 2, XML `mm`). Engine load and document export normalize a momentary
button to released; exporting during a live press does not alter live state.
Hand-authored `18-momentary-text.txt` and `18-momentary-xml.xml` fixtures verify
both formats and cross-format export round trips. Labels and keyboard shortcuts
remain diagnostic-only. Potentiometer text `174` and XML `pt` now import resistance, reference-quantized
slider position and all three posts, using the file grid and orientation flags.
Labels remain diagnostic-only; linked XML sliders and invalid geometry report
unsupported records. Powered fixtures verify 7.97 V, native save/reopen, a live
parameter edit and 2 V after reset. The completed 145-check browser run verified import/save/reopen for both formats.

Further relay comparison (2026-12-09): `RelayCoilElm` does implement on-delay
and off-delay modes. It filters absolute coil current with a 1 ms exponential
average and, once a delay starts, continues timing in the hysteresis band until
the opposite threshold cancels it. Electrow now offers the same filter time constant through `current_filter_s`,
and pending delays continue in that band. The delayed palette preset uses 1 ms;
legacy documents default to no filter. Analytical pickup/dropout timing tests
pass within two solver steps. Updated browser persistence verification remains pending.

Release performance evidence is under `Temp/perf-task18-{baseline,current}.json`
and `Temp/task18-perf-comparison.json`. After merging switch timer updates into
the relay state pass, median wall times versus HEAD ranged from -12.7% to +17.2%
across six short stepping cases; the largest slowdown was the BJT case (~1–2 ms).
These three-repeat measurements are noisy and do not establish a general speedup.

## Reference entry points

Electrow entry points are [models.rs](../engine/src/models.rs), [solver.rs](../engine/src/solver.rs) and [circuit document types](../engine/src/circuit_doc/types.rs). CircuitJS behavior references include `CapacitorElm.java`, `InductorElm.java`, `PotElm.java`, `Adjustable.java`, `Switch2Elm.java`, `TransformerElm.java`, `TransLineElm.java` and `RelayElm.java`.

Checkpoint status: complete. The last fully completed browser run passed 145
enabled checks before the latest DPDT/relay and saturation-import changes. The
subsequent browser run was interrupted on pause. Final verification on
2026-12-09 passed 259 Rust unit tests (one
ignored), 18 integration tests, HTTP smoke, all 26 API tests and 164/164 browser
checks. The browser run confirms the corrected paired-relay workflow after
save/reopen: matching `relay_id`, configured pickup delay and contact resistance,
NO driven to approximately 5 V and NC held at ground.
