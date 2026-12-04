# Magnetics XML import gap

## Status

Reviewed on 2026-12-04. The reference format mappings are established, but Electrow's XML importer does not yet support tapped transformers, custom transformers, or transmission lines.

## Reference mappings

`engine/src/xml_import.rs` currently handles the simple transformer tag `T`, but has no cases for the following reference XML element tags:

| Component | XML tag | Reference attributes |
| --- | --- | --- |
| Tapped transformer | `tt` | `in`, `ra`, `co`; saved state `c0`, `c1`, `c2` |
| Custom transformer | `CustomTransformer` | `in`, `cc`, `ds`, `nc`; saved state `ci` |
| Transmission line | `tl` | `de`, `im`, `wi` |

These are defined in the read-only reference sources:

- `ref_LVLabs/src/com/lushprojects/circuitjs1/client/TappedTransformerElm.java`
- `ref_LVLabs/src/com/lushprojects/circuitjs1/client/CustomTransformerElm.java`
- `ref_LVLabs/src/com/lushprojects/circuitjs1/client/TransLineElm.java`
- `ref_LVLabs/src/com/lushprojects/circuitjs1/client/CircuitElm.java` (default XML tag derivation)

For custom transformers, the reference's default tag is the class name without the `Elm` suffix. Its winding description (`ds`) determines the dynamic terminal count, so import should use Electrow's winding-description parser and validate geometry/nodes against the resulting count.

## Follow-up

Add focused XML import fixtures for all three tags, including custom winding descriptions and malformed attributes. Preserve the existing import-report behavior for unsupported saved transient state and unsupported transmission-line loss. XML export was not evaluated in this review and should be treated as a separate scope until verified.
