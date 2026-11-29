# 15. Circuit files, sharing and import feedback

## Current behavior

The UI has New, Open and Save actions for named server-side JSON files, paste-in import for Electrow JSON, Falstad text and reference XML, and an inline JSON export panel. Auto-detect chooses XML for leading `<` and text for everything else. The import command already returns unsupported records and warnings, which are available in the raw response panel.

## Work

- [ ] Detect Electrow JSON, Falstad text and reference XML in both pasted and opened files. Display imported counts, unsupported line/type/reason and warnings in a readable report. Make partial import an explicit choice and keep the current document available if the import is cancelled or fails.
- [ ] Add file picker, drag/drop, download as Electrow JSON, and distinct Save and Save As behavior while retaining server file operations. Warn when replacing unsaved changes and offer local draft recovery.
- [ ] Add Falstad text export for the supported subset. Document unavailable elements and settings in the export UI, and verify the supported subset through reimport. Track expansion to named models, scopes and other records in the owning tasks.
- [ ] Add shareable links for bounded circuits that can open locally without a remote share service. Treat CircuitJS compressed links as a compatibility slice with an explicit decode limit and import report.
- [ ] Add PNG export and print layout. Follow up with SVG export if symbol and annotation geometry can be reused without maintaining a second schematic representation.

## Acceptance checks

- [ ] Open known examples in all three auto-detected formats. Import a mixed supported/unsupported dump and verify the report and cancellation behavior.
- [ ] Save a modified circuit under a new name, download it, and reopen it with the same settings and geometry after [Task 13](13-schematic-editing-and-geometry.md).
- [ ] Export a supported CircuitJS circuit as text and load it again with the same connections, values and polarity. Test malformed links and oversized input.

Electrow entry points are [app.js](../web/app.js), [backend file endpoints](../backend/server.py), [Falstad importer](../engine/src/falstad/mod.rs) and [XML importer](../engine/src/xml_import.rs). CircuitJS behavior references include `CircuitLoader.java`, `LoadFile.java`, `ExportAsUrlDialog.java`, `ExportAsLocalFileDialog.java` and `ExportAsImageDialog.java`.
