# Magnetics CircuitJS XML export

## Status

Implemented in `engine/src/xml_export.rs` and exposed as CircuitJS XML in the Import / Export panel. See `Reviews/magnetics-xml-import.md` for the reference XML tags, attributes, and current import behavior.

## Scope

Add CircuitJS-compatible XML export for tapped transformers (`tt`), custom transformers (`CustomTransformer`), and transmission lines (`tl`). Define how the exporter handles other supported circuit elements, simulation-saved state, and unsupported or lossy data; report omissions rather than silently dropping them. Expose the format in the existing export UI.

## Acceptance criteria

- Exported magnetic elements use the reference XML attributes and preserve Electrow geometry and parameters.
- Custom transformer winding descriptions and dynamic terminal counts survive export/import round trips.
- Saved winding state is represented when supported; unsupported state is called out in export notes.
- Tests cover each magnetic element and import-export-import round trips, including malformed or unsupported data.
- Existing JSON and Falstad export behavior remains unchanged.

## Implementation notes

The exporter emits supported CircuitJS XML elements, including tapped transformers, custom transformers, and transmission lines. Unsupported elements and parameters are listed as skipped entries. Export notes call out loss of Electrow IDs/node labels and the zeroed magnetic winding-current state, which is not available from the current engine document. Rust unit tests cover magnetic round trips, malformed or unsupported data, and the XML-importable element set.
