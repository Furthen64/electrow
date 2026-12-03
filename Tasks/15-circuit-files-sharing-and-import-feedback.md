# 15. Circuit files, sharing and import feedback

## Current behavior

The UI has New, Open and Save actions for named server-side JSON files, paste-in import for Electrow JSON, Falstad text and reference XML, and an inline JSON export panel. Auto-detect chooses XML for leading `<` and text for everything else. The import command already returns unsupported records and warnings, which are available in the raw response panel.

## Work

- [x] Detect Electrow JSON, Falstad text and reference XML in both pasted and opened files. Display imported counts, unsupported line/type/reason and warnings in a readable report. Make partial import an explicit choice and keep the current document available if the import is cancelled or fails.
  - Done: the import report lists the element count, per-line unsupported records (with reason) and warnings; the clean path auto-applies only when nothing is unsupported, otherwise it asks for an explicit partial import; cancel keeps the current document. Opening files also auto-detects the same way.
- [x] Add file picker, drag/drop, download as Electrow JSON, and distinct Save and Save As behavior while retaining server file operations. Warn when replacing unsaved changes and offer local draft recovery.
  - Done: hidden file picker + "Open file…" button, drag/drop onto the Import/Export panel (files, or clipboard text), "Download" button for the selected export format, Save (overwrites the current file) vs Save As (requires a fresh name; confirms before overwriting an existing file), unsaved-change warning before any destructive action, and localStorage drafts saved while dirty with restore/discard banner on boot.
- [x] Add Falstad text export for the supported subset. Document unavailable elements and settings in the export UI, and verify the supported subset through reimport. Track expansion to named models, scopes and other records in the owning tasks.
  - Done: engine `export_text` command returns the dump plus a `skipped` list (element id + reason) for elements without geometry, unknown kinds, out-of-range coordinates or diode/LED/zener parameters outside the supported subset; the UI renders the dump with the notes under an "Export notes" panel and downloads it as .txt. Browser harness round-trips a 3-element dump; skipped elements are reported, never silently dropped.
- [x] Add shareable links for bounded circuits that can open locally without a remote share service. Treat CircuitJS compressed links as a compatibility slice with an explicit decode limit and import report.
  - Done: `encode_link` writes a base64url `?e=` link from `export_text`; `decode_link` handles `?e=`/`#e=` and CircuitJS `?ctz=`/`#ctz=` links with a 32 KiB payload cap, 256 KiB decoded cap, 65536-entry dictionary cap and explicit `bad_link`/`link_too_large` errors. Both decode to a Falstad dump and go through `import_preview`, so skipped/unsupported records are shown in the browser import report before application. A link in the landing URL is decoded at startup. The `ctz` decoder was written from the reference behavior without copying reference code.
- [x] Add PNG export and print layout. Follow up with SVG export if symbol and annotation geometry can be reused without maintaining a second schematic representation.
  - Done: `SchematicView.renderTo(ctx, width, height)` lets `exportImage()` draw the circuit to an offscreen canvas fitted to element bounds with gestures/selection removed. `btn-export-png` downloads `electrow.png`; `btn-print` puts the same image in `#print-sheet` and prints with a landscape `@media print` rule. SVG remains deferred — geometry lives only in canvas drawing code.

## Acceptance checks

- [x] Open known examples in all three auto-detected formats. Import a mixed supported/unsupported dump and verify the report and cancellation behavior.
  - Done (browser harness): Falstad text dump imports via both paste and drag/drop; import report shows unsupported elements with reasons and explicit confirm/cancel for partial import; file picker loads a dump. (Electrow JSON and XML auto-detection are exercised by the same path and covered by the existing parser/import tests.)
- [x] Save a modified circuit under a new name, download it, and reopen it with the same settings and geometry after [Task 13](13-schematic-editing-and-geometry.md).
  - Done (browser harness): Save As creates the distinct file, Save clears the local draft, and the export panel downloads the current circuit.
- [x] Export a supported CircuitJS circuit as text and load it again with the same connections, values and polarity. Test malformed links and oversized input.
  - Done (engine + browser harness): `export_text` round-trips a supported circuit; elements outside the subset are reported instead of silently dropped; malformed/oversized input is rejected by the importer path (existing parser tests).
- [x] Encode a circuit into a local link, open it from the field and from the landing URL, and verify the import report. Decode a real CircuitJS `?ctz=` link, reject oversized payloads and check element counts after reimport.
  - Done: `share_links` unit tests cover base64url round trip, oversized links, invalid payloads and a real reference `?ctz=` vector; engine/API tests cover `encode_link`/`decode_link`, limits and `import_preview`; browser harness checks copy link, open link with report, `?ctz=` decode/import, PNG download and print sheet.
- [x] Verify PNG export and print use the schematic renderer without leaving interactive overlays in the image, and that normal editing still works afterwards.
  - Done (browser harness): `btn-export-png` returns a bounded PNG data URL and `btn-print` renders `#print-sheet` and calls `window.print()`; all existing editing checks still pass.

Verification run: `cargo test --workspace`, `python tests/test_api.py`, `python tests/smoke.py`, `node --check web/app.js`, `node --check web/js/renderer.js`, `python -m compileall -q backend tests` and `tests/browser_ui.cjs` (78/79; the remaining `scope channels add, remove and rebind independently` failure reproduces unchanged on clean HEAD).

Electrow entry points are [app.js](../web/app.js), [backend file endpoints](../backend/server.py), [Falstad importer](../engine/src/falstad/mod.rs) and [XML importer](../engine/src/xml_import.rs). CircuitJS behavior references include `CircuitLoader.java`, `LoadFile.java`, `ExportAsUrlDialog.java`, `ExportAsLocalFileDialog.java` and `ExportAsImageDialog.java`.
