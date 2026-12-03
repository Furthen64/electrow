# File formats and sources (overview)

This is the bird's-eye view of the file formats Electrow reads, writes and is
converted from/to. For the Electrow circuit JSON spec see
[circuit-format.md](circuit-format.md); for the three reference snapshots and
their versions see [reference-analysis.md](reference-analysis.md) and
[source-inventory.json](source-inventory.json).

**Repo rule:** the reference snapshots (`ref_*`) are read-only. Do not copy
code out of them; port semantics (post geometry, flag meanings) and cite the
file and line in the doc.

## The sources

Electrow stands between three Java/GWT reference snapshots of "CircuitJS1" —
**Falstad** (the original circuit simulator, with several forks):

| Snapshot | Version markers | License | Build | What it writes |
|---|---|---|---|---|
| SEVA77 | app `1.3.2` (`pom.xml`), upstream `circuitjs1.java` `3.1.3js` | GPL-2.0-or-later | Maven + GWT 2.8.2 + NW.js | **text dump** (`.txt`) |
| Vactrol | upstream `4.1.4js`, fork `2.2.3`, app `0.1.0-beta.1` | GPL-3.0-or-later combined; upstream GPL-2.0-or-later | Gradle 8.7 + GWT + Electron | **XML** (`.txt`) |
| LVLabs | `4.1.3js`, fork `2.2.3` | GPL-2.0-or-later | Gradle 8.7 + GWT, browser-only | **XML** (`.txt`) |

All three read both the text dump and the XML document. All three save
`.txt` files (`ExportAsLocalFileDialog` appends `.txt`) regardless of content.

- **Falstad / SEVA77** — the monolithic original. Its `dumpCircuit()` writes the
  legacy text format: a `$` options line followed by one line per element
  (`CirSim.java`, `dumpCircuit` / `dumpOptions`).
- **Vactrol / LVLabs** — the refactored forks. Their `dumpCircuit()` writes XML
  via `XMLSerializer.dumpCircuit()` — the text writer in `CirSim.java` is
  commented out. Note the shipped example circuits under
  `.../public/circuits/*.txt` are **text dumps**, so the text format is a live
  compatibility path, not a museum piece.

All three parse by leading character: `<` → XML, `$` (or anything else) → text.

## The formats

### 1. Falstad text dump — legacy text format

One line per element, `<type> <x1> <y1> <x2> <y2> <flags> [params...]`, plus one
`$` options line at the top if the file starts with `$`.

- Header (`$` line, optional): `$ <flags> <maxTimeStep> <speed/iter-count> <currentBar> <voltageRange> [powerBar [minTimeStep]]`.
  - Flags bits (inverse bits are negative-state for volts/values): bit 0 (1) dots, bit 1 (2) small grid, bit 2 (4) hide volts, bit 3 (8) power on, bit 4 (16) hide values, bit 5 (32) linear scale in afilter, bit 6 (64) adjust time step, bit 7 (128) auto DC on reset.
  - Only `flags`, `maxTimeStep` and `voltageRange` drive engine behavior (`adjust_time_step` + `auto_dc_on_reset` are derived; speed/iter-count and currentBar are UI scales and are dropped).
- Type tokens: single characters `w g r v i c l d s t f` (+ `162` for LED, `'!'`/`'%'`/`'?'`/`'B'` afilter-bookkeeping lines, `h` hints, `o` scopes, `.` custom composites). Numeric ids (e.g. `403` scope, `32`/`34`/`38` model/adjustable records) are reported unsupported by Electrow rather than guessed.
- Param encodings per kind are mapped by Electrow's importer (`engine/src/falstad/`); e.g. `r` takes `resistance_ohm`; `v` takes `waveform frequency maxVoltage bias [phaseShift] [dutyCycle]`; `i` takes current-in-A with voltage-limit reported unsupported.
- **No version field.** The format evolves implicitly: the header grows optional trailing fields, and element tokens/encodings are added over time. Readers cannot rely on a `v1` sentinel — the only invariants are the header layout's first five fields and the element-line shape. This is the honest reason the Electrow importer reports unsupported/malformed records instead of assuming a version.

**Writers:** SEVA77 (native). **Readers:** all three, plus Electrow.
**Electrow export (`export_text`):** same layout, constrained subset — the dump is never silently re-shaped; elements without geometry, with unknown kinds, with out-of-range coordinates, or with diode/LED/zener parameters outside the supported subset are listed in the `skipped` array with reasons, and re-import is the verification path.

### 2. Reference XML — the native format of Vactrol and LVLabs

One XML document per circuit, saved as `.txt`. The reference serializer
(`XMLSerializer.dumpCircuit()`) produces:

```xml
<cir f=".." ts=".." ic=".." cb=".." vr=".." pb=".." mts=".." st="..">
  <tag x="x1 y1 x2 y2" f=".." ...model-attrs.../>
  ...
</cir>
```

- Root `<cir>` carries the same options as the text header: `f` flags (same bit layout), `ts` max time step, `ic` iter-count / speed, `cb` currentBar, `vr` voltage range, `pb` powerBar, `mts` min time step, and `st` solver type (only written when nonzero).
- Each element is a child tag (`w`, `g`, `r`, `v`, `i`, `c`, `l`, `d`, `s`, `t`, `f`, …) whose attributes carry the model-specific parameters. Base elements write `x="x1 y1 x2 y2"` and `f="<flags>"`. Example from the reference: `<v wf="0" maxv="10.0" bias="0.0"/>` (`<v>` also writes `fr` when the waveform is not DC, plus `phaseShift`/`dutyCycle`/`riseTime`/`ir` when non-default), `<r r="1000"/>`, `<t pn=".." be=".." mo=".." vbe=".." vbc=".."/>`, `<f mo=".." vt=".." be=".."/>`.
- SEVA77 does **not** write XML. Only Vactrol and LVLabs write it.

The reference loader (`XMLDeserializer`) reads the document by attribute *name* and does not validate the root tag, so both reference forks are happy with `<cir>`.

**Important — Electrow's own XML importer is not byte-compatible with the reference native format.** `engine/src/xml_import.rs` parses a normalized variant:

```xml
<circuit f=".." ts=".." ic=".." cb=".." vr=".." pb=".." mts=".." st="..">
  <tag x="x1 y1 x2 y2" f=".." ...same attr names as above.../>
</circuit>
```

The root **must** be `<circuit>` — a file saved by Vactrol/LVLabs (`<cir>` root) is rejected with `root element is <cir>; expected <circuit>` (verified by direct `load_circuit` call). This is flagged here rather than hidden: fixing the engine to accept `<cir>` as an alias is a follow-up item, not a silent feature.

**Writers:** Vactrol and LVLabs (native `.txt` container). **Readers:** all three, plus Electrow (with the root-tag caveat above).

### 3. Electrow circuit JSON — our native format (schema v1)

A versioned JSON document (`format: "electrow-circuit"`, `version: 1`). See [circuit-format.md](circuit-format.md) for the full schema.

- Connectivity is explicit: `elements[].nodes` carries the node ids (the reference-import path derives them from endpoint coordinates at load time); geometry is optional and carries only display coordinates.
- `options` carries `flags`, `max_time_step_s`, `min_time_step_s`, `adjust_time_step`, `auto_dc_on_reset`, `voltage_range`.
- Round-trip: `load_circuit` → engine → `export_circuit` yields the same document (same element order, sorted params, stable key order). Re-parse is byte-stable.
- Written by the UI and by `export_circuit`; read by `load_circuit` with `format: "electrow-json"`.

### 4. Electrow's Falstad text export — subset of format 1

`export_text` emits the same legacy text dump layout (`$` header + one line per element) for the supported subset, with no implicit defaults. The result is `{type: "text", text, skipped, warnings}`:

- `text` — the dump (safe to re-import).
- `skipped` — `[{element_id, reason}]` for elements the reference cannot represent (missing geometry, unknown kind, out-of-range coords, diode/LED/zener parameters outside the supported subset).
- `warnings` — informational notices.

This is deliberately **not** a full dump of the CircuitJS feature set — scopes, custom models, subcircuits, hints and afilter lines are out of scope and are skipped with reasons, not simulated.

## Detection and selection

| Input | Auto-detect rule | `load_circuit` format |
|---|---|---|
| starts with `<` | XML | `xml` |
| starts with `{` | Electrow JSON | `electrow-json` |
| otherwise | text | `text` / `falstad-text` |

The UI lets you override the auto-detect; the engine validates whatever is given. `text` and `falstad-text` are interchangeable aliases.

## Deferred / not yet written (tracked in Task 15)

- **CircuitJS compressed links** — a shareable URL format (CircuitJS-style compressed links) with an explicit decode limit and import report. Not implemented; do not wire into this doc as if it exists.
- **PNG / print layout** — export of the rendered schematic. Not implemented.
- **XML writer** — Electrow reads but does not write reference XML; if a reference-compatible export becomes a requirement, target the `<cir>` root (see the caveat above) and add it to this doc.
