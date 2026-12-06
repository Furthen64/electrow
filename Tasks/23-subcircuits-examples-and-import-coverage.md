# 23. Subcircuits, examples and import coverage

## Current behavior

Electrow includes built-in divider, RL/RLC transient, induction-timing and BJT examples in a categorized, searchable Circuits menu. The importers handle a subset of CircuitJS component records, with scope and other metadata records reported as unsupported. Vactrol is already modeled in Rust, while dump type `391` and its four-post geometry are unsupported. CircuitJS ships a categorized circuit catalog and has reusable subcircuits with named pins.

## Work

- [x] Add a categorized Circuits menu and searchable examples for circuits that run on existing models. Add a rectifier, filters, an op-amp amplifier and a logic counter as their required models land. Use Electrow-authored examples or review provenance before bundling donor assets.
- [ ] Maintain a compatibility matrix by format and reference record across core and fork-specific features. Sample actual dumps from the local catalogs and record the blocking component, geometry, option or metadata records. Keep supported and unsupported fixtures under version control with provenance appropriate to their contents.
- [ ] Add Vactrol type `391` and its matching XML representation where present in the reference. Map all four posts and their orientation to the existing model. Add scope, labeled-node, model and adjustable metadata as the associated features land, preserving references to elements.
- [ ] Add named subcircuit definitions and instances with explicit pins, parameter overrides and independent instance state. Validate references and recursive definitions. Add create-from-selection, editing and instance placement controls.
- [ ] Import supported CircuitJS subcircuit definitions/instances and map persisted pin IDs. Verify unsupported nested features appear in the import report.

## Acceptance checks

- [ ] Every enabled built-in example opens through the normal UI, runs without unsupported records, and passes a circuit-specific measurement check.
- [ ] Import a Vactrol dump and verify LED and cell posts visually and electrically. Include one rotated or mirrored case.
- [ ] Save and load two instances of one RC or logic subcircuit with independent state and different inputs. Reject missing or cyclic definitions with actionable diagnostics.

Electrow entry points are [Falstad importer](../engine/src/falstad/mod.rs), [reference XML importer](../engine/src/xml_import.rs), [terminal geometry](../engine/src/import_common.rs) and [existing fixtures](../tests/fixtures). CircuitJS behavior references include `public/setuplist.txt` and the companion `public/circuits/` directory, plus `CircuitLoader.java`, `CustomCompositeElm.java`, `EditCompositeModelDialog.java` and `VactrolElm.java`.
