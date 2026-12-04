# Magnetics XML import gap

## Status

Reviewed on 2026-12-04. The import gap identified in this review is implemented in the current worktree: Electrow now imports tapped transformers, custom transformers, and transmission lines. XML export remains a separate, unimplemented scope.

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

## Implementation notes

The importer maps the reference attributes listed above, derives terminal nodes through the shared geometry import pipeline, rejects invalid model attributes and custom winding descriptions, and reports nonzero saved winding currents as unsupported state. Tests cover defaults, dynamic custom terminal counts, geometry connectivity, malformed values, document persistence, and loading through the engine command.

XML export remains unimplemented; add it as a separate task if required rather than implying support from these import mappings.
